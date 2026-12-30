//! Worker-only, bounded Git worktree discovery. A listed path is never authority to write.
use super::{Backend, Failure, Lease, validate};
use crate::{Cancel, Kind, Location, Operation, Options, Repository, Snapshot, Summary};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
mod safety;
use safety::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyId(pub PathBuf);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub root: PathBuf,
    pub main: bool,
    pub bare: bool,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub lock: Option<String>,
    pub prunable: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub location: Location,
    pub summary: Summary,
    pub operation: Option<Operation>,
    index: Option<[u8; 32]>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Local(Failure),
    Destination,
    Occupied,
    Locked,
    Unsafe,
    Invalid,
    Unknown,
}
impl Issue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Local(e) => e.message(),
            Self::Destination => {
                "Choose a new absolute directory under an existing canonical parent outside any repository."
            }
            Self::Occupied => {
                "Branch already checked out or unavailable. Open its worktree or choose another name."
            }
            Self::Locked => "Unlock this linked worktree separately before moving or removing it.",
            Self::Unsafe => {
                "Requires an inactive clean linked branch with no extra files, ignored content, nested repositories, special files or active operations."
            }
            Self::Invalid => {
                "Worktree identity changed or unavailable. Refresh and verify the paths with Git."
            }
            Self::Unknown => {
                "Git may have changed the branch or worktree. Inspect the family and destination before taking further action."
            }
        }
    }
}
impl From<Failure> for Issue {
    fn from(v: Failure) -> Self {
        Self::Local(v)
    }
}
impl From<crate::Error> for Issue {
    fn from(v: crate::Error) -> Self {
        Failure::from(v).into()
    }
}
impl From<std::io::Error> for Issue {
    fn from(v: std::io::Error) -> Self {
        Failure::from(v).into()
    }
}
type Result<T> = std::result::Result<T, Issue>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    New(String),
    Existing(String),
    Detached,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Add {
        destination: PathBuf,
        source: Source,
        commit: String,
    },
    Lock(String),
    Unlock,
    Move(PathBuf),
    Repair(PathBuf),
    Remove,
}
#[derive(Debug)]
pub struct Family {
    snap: Arc<Snapshot>,
    entries: Vec<Member>,
    config: Option<[u8; 32]>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Review {
    family: FamilyId,
    target: Member,
    inspection: Inspection,
    action: Intent,
}
impl Review {
    pub fn target(&self) -> &Member {
        &self.target
    }
    pub fn action(&self) -> &Intent {
        &self.action
    }
    pub fn inspection(&self) -> &Inspection {
        &self.inspection
    }
    pub fn destination(&self) -> &Path {
        match &self.action {
            Intent::Add { destination, .. }
            | Intent::Move(destination)
            | Intent::Repair(destination) => destination,
            _ => &self.target.root,
        }
    }
}
#[cfg(unix)]
fn native(bytes: &[u8]) -> Result<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Ok(std::ffi::OsString::from_vec(bytes.to_vec()).into())
}
#[cfg(not(unix))]
fn native(bytes: &[u8]) -> Result<PathBuf> {
    Ok(std::str::from_utf8(bytes)
        .map_err(|_| Issue::Invalid)?
        .into())
}
fn list(b: &Backend) -> Result<Vec<Member>> {
    let raw = b.run(&["worktree", "list", "--porcelain", "-z"], &[])?;
    let mut entries = Vec::new();
    let mut fields = raw.split(|v| *v == 0);
    while let Some(line) = fields.next().filter(|s| !s.is_empty()) {
        b.cancel.check()?;
        if entries.len() >= 4096 {
            return Err(Failure::OutputLimit.into());
        }
        let root = native(line.strip_prefix(b"worktree ").ok_or(Issue::Invalid)?)?;
        if !root.is_absolute() {
            return Err(Issue::Invalid);
        }
        let mut m = Member {
            root,
            main: entries.is_empty(),
            bare: false,
            head: None,
            branch: None,
            lock: None,
            prunable: None,
        };
        for f in fields.by_ref().take_while(|v| !v.is_empty()) {
            let (key, val) = f.split_at(f.iter().position(|v| *v == b' ').unwrap_or(f.len()));
            let value = val.strip_prefix(b" ").unwrap_or(val);
            let string = || {
                std::str::from_utf8(value)
                    .map(str::to_owned)
                    .map_err(|_| Issue::Invalid)
            };
            match key {
                b"HEAD" => m.head = Some(string()?),
                b"branch" => m.branch = Some(string()?),
                b"bare" => m.bare = true,
                b"locked" => m.lock = Some(String::from_utf8_lossy(value).into_owned()),
                b"prunable" => m.prunable = Some(String::from_utf8_lossy(value).into_owned()),
                b"detached" => (),
                _ => return Err(Issue::Invalid),
            }
        }
        entries.push(m);
    }
    if entries.is_empty() {
        return Err(Issue::Invalid);
    }
    let mut roots = std::collections::HashSet::new();
    if entries.iter().any(|m| !roots.insert(&m.root)) {
        return Err(Issue::Invalid);
    }
    Ok(entries)
}
impl Family {
    pub fn discover(snap: Arc<Snapshot>, c: &Cancel) -> Result<Self> {
        let repo = Repository::open(&snap.location.root, c)?;
        if repo.location() != snap.location.as_ref() {
            return Err(Issue::Invalid);
        }
        let b = Backend::inspect(&snap, c)?.local_config();
        let entries = list(&b)?;
        let config = super::fingerprint(&snap.location.common_dir.join("config"))?;
        Ok(Self {
            snap,
            entries,
            config,
        })
    }
    pub fn id(&self) -> FamilyId {
        FamilyId(self.snap.location.common_dir.clone())
    }
    pub fn entries(&self) -> &[Member] {
        &self.entries
    }
    pub fn active(&self) -> &Path {
        &self.snap.location.root
    }
    pub fn matches(&self, s: &Snapshot) -> bool {
        self.snap.location == s.location && self.snap.metadata.head == s.metadata.head
    }
    fn member(&self, path: &Path) -> Result<&Member> {
        self.entries
            .iter()
            .find(|e| e.root == path)
            .ok_or(Issue::Invalid)
    }
    pub fn inspect(&self, path: &Path, c: &Cancel) -> Result<Inspection> {
        let m = self.member(path)?;
        inspect(m, &self.snap.location.common_dir, c)
    }
    pub fn recheck(&self, c: &Cancel) -> Result<()> {
        let next = Self::discover(self.snap.clone(), c)?;
        if next.entries != self.entries || next.config != self.config {
            return Err(Issue::Invalid);
        }
        Ok(())
    }
    pub fn prepare(&self, path: &Path, action: Intent, c: &Cancel) -> Result<Review> {
        validate(&self.snap, c)?;
        let b = Backend::inspect(&self.snap, c)?.local_config();
        let family = self.id();
        if self.config != super::fingerprint(&family.0.join("config"))? || list(&b)? != self.entries
        {
            return Err(Issue::Invalid);
        }
        policy(&b)?;
        let target = self.member(path)?.clone();
        let inspection = if let Intent::Repair(to) = &action {
            repair(self, &target, to, c)?
        } else {
            inspect(&target, &family.0, c)?
        };
        if inspection.operation.is_some() {
            return Err(Failure::Operation.into());
        }
        match &action {
            Intent::Add {
                destination,
                source,
                commit,
            } => {
                if path != self.active() {
                    return Err(Issue::Invalid);
                }
                destination_ok(destination, self)?;
                validate_source(self, &b, source, commit, c)?;
            }
            _ if target.main || target.bare => return Err(Issue::Unsafe),
            Intent::Lock(reason)
                if target.lock.is_none()
                    && reason.len() <= 180
                    && !reason.chars().any(char::is_control) => {}
            Intent::Unlock if target.lock.is_some() => (),
            Intent::Repair(_) => (),
            Intent::Remove | Intent::Move(_) => {
                if target.lock.is_some() {
                    return Err(Issue::Locked);
                }
                if path == self.active()
                    || target.branch.is_none()
                    || !inspection.summary.clean()
                    || inspection.summary.ignored > 0
                {
                    return Err(Issue::Unsafe);
                }
                if let Intent::Move(to) = &action {
                    destination_ok(to, self)?
                }
                verify_files(&b, &target, &inspection, c)?;
            }
            _ => return Err(Issue::Invalid),
        }
        Ok(Review {
            family,
            target,
            inspection,
            action,
        })
    }
    pub fn apply(&self, plan: &Review, c: &Cancel) -> Result<Option<Location>> {
        let _lease = Lease::take(&self.snap.location)?;
        if self.prepare(&plan.target.root, plan.action.clone(), c)? != *plan {
            return Err(Issue::Invalid);
        }
        let b = Backend::inspect(&self.snap, c)?.local_config();
        let root = &plan.target.root;
        let mut cmd = b.cmd(&["worktree"]);
        // Git needs to choose the new checkout's own index, not the private plumbing index.
        cmd.env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_DIR");
        match &plan.action {
            Intent::Add {
                destination,
                source,
                commit,
            } => {
                cmd.args(["add", "--no-guess-remote"]);
                let mut base = commit.as_str();
                match source {
                    Source::New(name) => {
                        cmd.args(["--no-track", "-b", name]);
                    }
                    Source::Existing(name) => base = name,
                    Source::Detached => {
                        cmd.arg("--detach");
                    }
                }
                cmd.arg("--").arg(destination).arg(base);
            }
            Intent::Lock(reason) => {
                cmd.arg("lock");
                if !reason.is_empty() {
                    cmd.arg("--reason").arg(reason);
                }
                cmd.arg("--").arg(root);
            }
            Intent::Unlock => {
                cmd.args(["unlock", "--"]).arg(root);
            }
            Intent::Repair(to) => {
                cmd.args(["repair", "--"]).arg(to);
            }
            Intent::Move(to) => {
                cmd.args(["move", "--"]).arg(root).arg(to);
            }
            Intent::Remove => {
                cmd.args(["remove", "--"]).arg(root);
            }
        }
        c.check()?;
        crate::process::run(&mut cmd, crate::process::Policy::Commit, c)
            .map_err(|_| Issue::Unknown)?;
        self.verify(plan, c).map_err(|_| Issue::Unknown)
    }
    fn verify(&self, plan: &Review, c: &Cancel) -> Result<Option<Location>> {
        let next = Self::discover(self.snap.clone(), c)?;
        let old = &plan.target;
        let added = matches!(plan.action, Intent::Add { .. });
        if next.entries.len() + usize::from(plan.action == Intent::Remove)
            != self.entries.len() + usize::from(added)
        {
            return Err(Issue::Unknown);
        }
        let by_root: std::collections::HashMap<_, _> =
            next.entries.iter().map(|m| (&m.root, m)).collect();
        for m in &self.entries {
            if (added || m.root != old.root) && by_root.get(&m.root).copied() != Some(m) {
                return Err(Issue::Unknown);
            }
        }
        if matches!(
            plan.action,
            Intent::Remove | Intent::Move(_) | Intent::Repair(_)
        ) && (next.member(&old.root).is_ok() || old.root.try_exists()?)
        {
            return Err(Issue::Unknown);
        }
        if plan.action == Intent::Remove {
            let refs = Repository::open(self.active(), c)?.metadata(c)?.references;
            if plan.inspection.location.git_dir.try_exists()?
                || !refs.iter().any(|r| {
                    Some(r.name.as_slice()) == old.branch.as_deref().map(str::as_bytes)
                        && Some(&r.target.0) == old.head.as_ref()
                })
            {
                return Err(Issue::Unknown);
            }
            return Ok(None);
        }
        let m = next.member(plan.destination())?;
        if let Intent::Lock(reason) = &plan.action
            && m.lock.as_deref() != Some(reason.trim_end())
        {
            return Err(Issue::Unknown);
        }
        let after = next.inspect(&m.root, c)?;
        if let Intent::Add { source, commit, .. } = &plan.action {
            let branch = match source {
                Source::Detached => None,
                Source::New(n) | Source::Existing(n) => Some(format!("refs/heads/{n}")),
            };
            if m.branch != branch || m.head.as_ref() != Some(commit) || !after.summary.clean() {
                return Err(Issue::Unknown);
            }
        } else if after.location.git_dir != plan.inspection.location.git_dir
            || m.head != old.head
            || m.branch != old.branch
            || m.lock.is_some() != matches!(plan.action, Intent::Lock(_))
        {
            return Err(Issue::Unknown);
        }
        Ok(Some(after.location))
    }
}
