//! Profile-backed investigation. Git ranks the actual DAG. Checkout is always separate.
use super::*;
use crate::advanced::namespace;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Good,
    Bad,
    Skip,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Start,
    Mark(Verdict),
    Checkout,
    End,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct State {
    version: u8,
    key: String,
    created: u128,
    branch: String,
    original: String,
    good: String,
    bad: String,
    marks: Vec<(String, Verdict)>,
    detached: Option<String>,
    pending: Option<String>,
    protected: bool,
}
#[derive(PartialEq, Eq)]
pub struct Session {
    state: State,
    pub candidate: Option<String>,
    pub remaining: Vec<String>,
    pub active: bool,
    pub good_subject: String,
    pub bad_subject: String,
    pub subject: String,
}
impl Session {
    pub fn branch(&self) -> &str {
        &self.state.branch
    }
    pub fn original(&self) -> &str {
        &self.state.original
    }
    pub fn boundaries(&self) -> (&str, &str) {
        (&self.state.good, &self.state.bad)
    }
    pub fn marks(&self) -> &[(String, Verdict)] {
        &self.state.marks
    }
    pub fn detached(&self) -> Option<&str> {
        self.state.detached.as_deref()
    }
    pub fn focus(&self) -> &str {
        self.candidate
            .as_deref()
            .unwrap_or_else(|| self.state.current_bad())
    }
}
fn valid(id: &str) -> bool {
    id.len() == 40 && oid(id)
}
impl State {
    fn current_bad(&self) -> &str {
        self.marks
            .iter()
            .rev()
            .find(|(_, v)| *v == Verdict::Bad)
            .map_or(&self.bad, |v| &v.0)
    }
    fn anchor(&self, b: &Backend, label: &str) -> String {
        format!(
            "{}{}-Bisect-{label}-{}",
            namespace(b),
            self.created,
            self.bad
        )
    }
    fn save(&self, dir: &Path) -> Result<()> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        if !fs::symlink_metadata(dir)?.is_dir() {
            return Err(Failure::Recovery.into());
        }
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self).map_err(|_| Failure::Recovery)?;
        file.as_file().sync_all()?;
        file.persist(dir.join(&self.key))
            .map_err(|_| Failure::Recovery)?;
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    }
}
impl Catalog {
    pub fn bisect_plan(&self, good: &str, bad: &str, c: &Cancel) -> Result<Session> {
        let head = self.head().filter(|v| v.local()).ok_or(Issue::Missing)?;
        let good = self.jump(good, c)?;
        let bad = self.jump(bad, c)?;
        if good == bad {
            return Err(Issue::History);
        }
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::Recovery)?
            .as_nanos();
        self.rank(
            State {
                version: 1,
                key: self.session_key(),
                created,
                branch: head.reference.clone(),
                original: head.tip.clone(),
                good,
                bad,
                marks: vec![],
                detached: None,
                pending: None,
                protected: false,
            },
            false,
            c,
        )
    }
    pub fn bisect_resume(&self, dir: &Path, c: &Cancel) -> Result<Option<Session>> {
        let key = self.session_key();
        let p = dir.join(&key);
        if dir.try_exists()? && !fs::symlink_metadata(dir)?.is_dir() {
            return Err(Failure::Recovery.into());
        }
        if !p.try_exists()? {
            return Ok(None);
        }
        let m = fs::symlink_metadata(&p)?;
        if !m.is_file() || m.len() > 65536 {
            return Err(Failure::Recovery.into());
        }
        let mut bytes = vec![];
        fs::File::open(p)?.take(65537).read_to_end(&mut bytes)?;
        let state: State = serde_json::from_slice(&bytes).map_err(|_| Failure::Recovery)?;
        Ok(Some(self.rank(state, true, c)?))
    }
    fn rank(&self, mut s: State, active: bool, c: &Cancel) -> Result<Session> {
        if s.version != 1
            || s.key != self.session_key()
            || !valid(&s.good)
            || !valid(&s.bad)
            || s.good == s.bad
            || !valid(&s.original)
            || s.marks.len() > 256
            || s.marks.iter().any(|(id, _)| !valid(id))
            || s.pending
                .iter()
                .chain(s.detached.iter())
                .any(|id| !valid(id))
            || !s.protected && (s.detached.is_some() || s.pending.is_some())
        {
            return Err(Failure::Recovery.into());
        }
        let b = Backend::new(&self.snap, c)?;
        self.fresh(&b)?;
        if b.loc.common_dir.join("shallow").try_exists()?
            || b.loc.common_dir.join("info/grafts").try_exists()?
            || b.loc.git_dir.join("BISECT_START").try_exists()?
        {
            return Err(Issue::History);
        }
        let head = self.head().ok_or(Issue::Missing)?;
        if !self
            .entries()
            .iter()
            .any(|v| v.local() && v.reference == s.branch && v.tip == s.original)
        {
            return Err(Failure::Stale.into());
        }
        if s.protected
            && !self
                .records(c)?
                .iter()
                .any(|v| v.reference == s.anchor(&b, "pending") && v.saved == s.original)
        {
            return Err(Failure::Recovery.into());
        }
        // Recover either observed endpoint after an interrupted switch. Never switch on resume.
        if let Some(target) = s.pending.take()
            && head.reference == "HEAD"
            && head.tip == target
        {
            s.detached = Some(target)
        }
        if let Some(target) = &s.detached {
            if head.reference != "HEAD" || head.tip != *target {
                return Err(Failure::Stale.into());
            }
        } else if head.reference != s.branch || head.tip != s.original {
            return Err(Failure::Stale.into());
        }
        if text(&b.run(&["merge-base", "--all", &s.good, &s.bad], &[])?)?.trim() != s.good {
            return Err(Issue::History);
        }
        let mut args = vec![
            "rev-list",
            "--bisect-all",
            s.current_bad(),
            "--not",
            &s.good,
        ];
        let mut skipped = HashSet::new();
        for (id, v) in &s.marks {
            match v {
                Verdict::Good => args.push(id),
                Verdict::Skip => {
                    skipped.insert(id.as_str());
                }
                Verdict::Bad => {}
            }
        }
        args.push("--");
        let data = b.run(&args, &[])?;
        let mut remaining = vec![];
        for line in text(&data)?.lines() {
            c.check()?;
            let id = line
                .split_ascii_whitespace()
                .next()
                .filter(|id| valid(id))
                .ok_or(Issue::History)?;
            if remaining.len() >= 50000 {
                return Err(Failure::OutputLimit.into());
            }
            remaining.push(id.to_owned())
        }
        if !remaining.iter().any(|id| id == s.current_bad()) {
            return Err(Issue::History);
        }
        let candidate = remaining
            .iter()
            .find(|id| id.as_str() != s.current_bad() && !skipped.contains(id.as_str()))
            .cloned();
        let subject = |id: &str| -> Result<String> {
            Ok(self
                .detail(id, c)?
                .message
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(240)
                .collect())
        };
        Ok(Session {
            good_subject: subject(&s.good)?,
            bad_subject: subject(&s.bad)?,
            subject: subject(candidate.as_deref().unwrap_or(s.current_bad()))?,
            state: s,
            candidate,
            remaining,
            active,
        })
    }
    /// Call only with the profile lock held. Re-read the reviewed state under the shared lease.
    pub fn bisect_decide(
        &self,
        dir: &Path,
        review: &Session,
        decision: Decision,
        c: &Cancel,
    ) -> Result<()> {
        let _lease = Lease::take(&self.snap.location)?;
        let mut state = review.state.clone();
        let b = Backend::new(&self.snap, c)?;
        let actual = self.bisect_resume(dir, c)?;
        if decision == Decision::Start {
            if actual.is_some() || review.active || self.rank(state.clone(), false, c)? != *review {
                return Err(Failure::Stale.into());
            }
            return state.save(dir);
        }
        if actual.as_ref() != Some(review) {
            return Err(Failure::Stale.into());
        }
        let candidate = || review.candidate.as_ref().ok_or(Issue::Missing);
        let pending = state.anchor(&b, "pending");
        match decision {
            Decision::Start => Err(Issue::History),
            Decision::Mark(verdict) => {
                let id = candidate()?;
                if state.detached.is_some() {
                    if state.detached.as_ref() != Some(id) {
                        return Err(Failure::Stale.into());
                    }
                    remote::pull::clean(&self.snap, &b)?
                }
                if state.marks.len() >= 256 {
                    return Err(Failure::OutputLimit.into());
                }
                state.marks.push((id.clone(), verdict));
                self.rank(state.clone(), true, c)?;
                state.save(dir)
            }
            Decision::Checkout => {
                let id = candidate()?;
                if state.detached.as_ref() == Some(id) {
                    return Err(Failure::Selection.into());
                }
                remote::pull::clean(&self.snap, &b)?;
                remote::pull::trees(&b, &[&state.original, id])?;
                if !state.protected {
                    if self.records(c)?.len() >= 32 {
                        return Err(Issue::RecoveryFull);
                    }
                    b.run(
                        &[
                            "update-ref",
                            "--no-deref",
                            &pending,
                            &state.original,
                            &"0".repeat(40),
                        ],
                        &[],
                    )
                    .map_err(|_| Issue::Uncertain)?;
                    state.protected = true;
                }
                state.pending = Some(id.clone());
                state.save(dir).map_err(|_| Issue::Uncertain)?;
                self.checkout(&b, None, id)?;
                state.detached = state.pending.take();
                state.save(dir).map_err(|_| Issue::Uncertain)
            }
            Decision::End => {
                if state.detached.is_some() {
                    let name = state
                        .branch
                        .strip_prefix("refs/heads/")
                        .ok_or(Issue::Missing)?;
                    self.checkout(&b, Some(name), &state.original)?;
                }
                if state.protected {
                    let done = state.anchor(&b, "complete");
                    b.run(
                        &["update-ref", "--no-deref", "--stdin"],
                        format!(
                            "create {done} {}\ndelete {pending} {}\n",
                            state.original, state.original
                        )
                        .as_bytes(),
                    )
                    .map_err(|_| Issue::Uncertain)?;
                }
                fs::remove_file(dir.join(&state.key)).map_err(|_| Issue::Uncertain)?;
                Ok(())
            }
        }
    }
}

/// Only standard Git refs and pseudo-refs are inspected. Never execute BISECT_LOG.
pub struct External {
    pub head: String,
    pub no_checkout: Option<String>,
    pub boundaries: Vec<(String, String)>,
}
impl Catalog {
    pub fn external_bisect(&self, c: &Cancel) -> Result<Option<External>> {
        let b = Backend::inspect(&self.snap, c)?.local_config();
        if self.snap.metadata.operation != Some(crate::Operation::Bisect)
            && !b.loc.git_dir.join("BISECT_START").try_exists()?
        {
            return Ok(None);
        }
        b.config()?;
        let head = self.jump("HEAD", c)?;
        let mut boundaries = vec![];
        let data = b.run(
            &[
                "for-each-ref",
                "--count=257",
                "--format=%(refname) %(objectname)",
                "refs/bisect/",
            ],
            &[],
        )?;
        for line in text(&data)?.lines() {
            let (key, id) = line.split_once(' ').ok_or(Issue::History)?;
            if boundaries.len() >= 256 || !oid(id) {
                return Err(Failure::OutputLimit.into());
            }
            boundaries.push((
                key.trim_start_matches("refs/bisect/").to_owned(),
                id.to_owned(),
            ))
        }
        let no_checkout = if b.loc.git_dir.join("BISECT_HEAD").try_exists()? {
            let raw = b.run(&["rev-parse", "--verify", "BISECT_HEAD^{commit}"], &[])?;
            let id = text(&raw)?.trim();
            if !oid(id) {
                return Err(Issue::History);
            }
            Some(id.to_owned())
        } else {
            None
        };
        Ok(Some(External {
            head,
            no_checkout,
            boundaries,
        }))
    }
}
