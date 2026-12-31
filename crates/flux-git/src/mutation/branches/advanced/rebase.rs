//! Replay privately with Git's index machinery. No intermediate checkout or todo execution.
use super::*;
use crate::mutation::conflict;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Instruction {
    Pick,
    Reword,
    Squash,
    Fixup,
    Drop,
    Edit,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub id: String,
    pub action: Instruction,
    pub message: String,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
    key: String,
    result: String,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rebase {
    branch: String,
    original: Vec<String>,
    base: String,
    pub onto: String,
    pub rows: Vec<Todo>,
    answers: Vec<Answer>,
}
#[derive(PartialEq, Eq)]
pub struct Pause {
    pub sources: Vec<Arc<Vec<String>>>,
    source: String,
    pub position: usize,
    pub path: Option<String>,
    pub result: String,
    pub regions: Vec<conflict::Region>,
    pub(super) key: String,
}
pub(super) struct Replay {
    pub tree: String,
    pub steps: Vec<Step>,
    pub pause: Option<Pause>,
}
impl Rebase {
    pub fn original(&self) -> &[String] {
        &self.original
    }
    pub fn base(&self) -> &str {
        &self.base
    }
    pub fn branch(&self) -> &str {
        &self.branch
    }
    pub fn request(&self) -> Request {
        Request::Rebase(Box::new(self.clone()))
    }
    pub fn answer(&mut self, p: &Pause, result: String) -> Result<()> {
        let row = self.rows.get_mut(p.position).ok_or(Issue::Missing)?;
        if row.id != p.source {
            return Err(Failure::Stale.into());
        }
        if p.path.is_none() {
            check_message(&result)?;
            row.message = result;
            row.action = Instruction::Reword;
        } else {
            if !conflict::supported(result.as_bytes()) || conflict::markers(&result) {
                return Err(Issue::Conflict);
            }
            self.answers.retain(|a| a.key != p.key);
            if self.answers.len() >= 16 {
                return Err(Failure::OutputLimit.into());
            }
            self.answers.push(Answer {
                key: p.key.clone(),
                result,
            });
        }
        Ok(())
    }
    /// Match only unambiguous exact earlier subjects.
    pub fn autosquash(&mut self) -> usize {
        let mut count = 0;
        for i in 1..self.rows.len() {
            let item = &self.rows[i];
            if item.action != Instruction::Pick {
                continue;
            }
            let Some((prefix, target)) =
                item.message.lines().next().and_then(|v| v.split_once("! "))
            else {
                continue;
            };
            let action = match prefix {
                "fixup" => Instruction::Fixup,
                "squash" => Instruction::Squash,
                _ => continue,
            };
            let hits: Vec<_> = self.rows[..i]
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    r.action == Instruction::Pick && r.message.lines().next() == Some(target)
                })
                .map(|(i, _)| i)
                .collect();
            if let [index] = hits.as_slice() {
                let mut at = index + 1;
                while at < i
                    && matches!(
                        self.rows[at].action,
                        Instruction::Fixup | Instruction::Squash
                    )
                {
                    at += 1
                }
                let mut row = self.rows.remove(i);
                row.action = action;
                self.rows.insert(at, row);
                count += 1
            }
        }
        count
    }
}
pub(super) fn check_message(msg: &str) -> Result<()> {
    if msg.len() > 65536 || msg.trim().is_empty() || msg.contains(['\0', '\u{fffd}']) {
        return Err(Failure::Message.into());
    }
    Ok(())
}
impl Catalog {
    /// Include the selected oldest commit through the attached tip.
    pub fn rebase(&self, first: &str, c: &Cancel) -> Result<Rebase> {
        let head = self.head().filter(|e| e.local()).ok_or(Issue::Missing)?;
        let mut id = head.tip.clone();
        let mut rows = vec![];
        loop {
            c.check()?;
            if rows.len() >= 16 {
                return Err(Failure::OutputLimit.into());
            }
            let d = self.detail(&id, c)?;
            let [parent] = d.parents.as_slice() else {
                return Err(Issue::Nonlinear);
            };
            if d.signature || d.message.contains('\r') || d.message.lines().count() > 1024 {
                return Err(Failure::Unsupported.into());
            }
            check_message(&d.message)?;
            rows.push(Todo {
                id: id.clone(),
                message: d.message,
                action: Instruction::Pick,
            });
            if id == first {
                rows.reverse();
                return Ok(Rebase {
                    branch: head.reference.clone(),
                    original: rows.iter().map(|r| r.id.clone()).collect(),
                    base: parent.clone(),
                    onto: parent.clone(),
                    rows,
                    answers: vec![],
                });
            }
            id = parent.clone();
        }
    }
    pub(super) fn replay(&self, x: &Sandbox, p: &Rebase) -> Result<Replay> {
        use Instruction::*;
        if x.b.loc.common_dir.join("hooks/pre-rebase").try_exists()? {
            return Err(Failure::Hooks.into());
        }
        let c = &x.b.cancel;
        let fresh = self.rebase(p.original.first().ok_or(Issue::Missing)?, c)?;
        if fresh.branch != p.branch
            || fresh.original != p.original
            || fresh.base != p.base
            || p.rows.len() != fresh.rows.len()
            || p.rows.iter().map(|r| &r.id).collect::<HashSet<_>>()
                != fresh.original.iter().collect()
        {
            return Err(Failure::Stale.into());
        }
        if p.onto.len() != 40 || !oid(&p.onto) || p.original.contains(&p.onto) {
            return Err(Issue::Missing);
        }
        self.resolve(x.b, &p.onto)?;
        let old = p.original.last().ok_or(Issue::Missing)?;
        if text(&x.run(&["merge-base", "--all", old, &p.onto], &[])?)?.trim() != p.base {
            return Err(Issue::History);
        }
        remote::pull::trees(x.b, &[&p.onto, &p.base])?;
        let mut out = Replay {
            tree: self.detail(&p.onto, c)?.tree,
            steps: vec![],
            pause: None,
        };
        let mut previous = out.tree.clone();
        for (position, row) in p.rows.iter().enumerate() {
            c.check()?;
            if row.action == Drop {
                continue;
            }
            let d = self.detail(&row.id, c)?;
            let [parent] = d.parents.as_slice() else {
                return Err(Issue::Nonlinear);
            };
            remote::pull::trees(x.b, &[&row.id])?;
            let base = self.detail(parent, c)?.tree;
            let combine = matches!(row.action, Squash | Fixup);
            if combine && out.steps.is_empty() {
                return Err(Failure::Selection.into());
            }
            let msg = if matches!(row.action, Reword | Edit) {
                &row.message
            } else {
                &d.message
            };
            check_message(msg)?;
            if row.action == Edit {
                out.pause = Some(Pause {
                    source: row.id.clone(),
                    position,
                    sources: vec![],
                    path: None,
                    result: msg.clone(),
                    regions: vec![],
                    key: format!("edit {} {}", row.id, out.tree),
                });
                return Ok(out);
            }
            let next = match x.merge(&base, &out.tree, &d.tree) {
                Ok(tree) => tree,
                Err(Issue::Conflict) => match resolve(x, &row.id, position, &out.tree, |key| {
                    p.answers
                        .iter()
                        .find(|a| a.key == key)
                        .map(|a| a.result.as_str())
                })? {
                    Ok(tree) => tree,
                    Err(pause) => {
                        out.pause = Some(pause);
                        return Ok(out);
                    }
                },
                Err(e) => return Err(e),
            };
            if next == out.tree || combine && next == previous {
                return Err(Failure::Empty.into());
            }
            if combine {
                let step = out.steps.last_mut().ok_or(Issue::Missing)?;
                step.tree = next.clone();
                if row.action == Squash {
                    step.message = format!("{}\n\n{}", step.message.trim_end(), msg);
                    check_message(&step.message)?
                }
            } else {
                previous = out.tree;
                out.steps.push(Step {
                    id: row.id.clone(),
                    tree: next.clone(),
                    message: msg.clone(),
                    author: d.author,
                })
            }
            out.tree = next
        }
        if out.steps.is_empty() {
            return Err(Failure::Empty.into());
        }
        Ok(out)
    }
}
pub(super) fn resolve<'a>(
    x: &Sandbox,
    source: &str,
    position: usize,
    ours: &str,
    answer: impl FnOnce(&str) -> Option<&'a str>,
) -> Result<std::result::Result<String, Pause>> {
    let data = x.run(&["ls-files", "--unmerged", "-z"], &[])?;
    let entries: Vec<_> = text(&data)?.split_terminator('\0').collect();
    if entries.len() != 3 {
        return Err(Issue::Conflict);
    }
    let mut path = None;
    let mut blobs = Vec::new();
    for (n, line) in entries.iter().enumerate() {
        let (head, name) = line.split_once('\t').ok_or(Issue::Conflict)?;
        if path.replace(name).is_some_and(|old| old != name) {
            return Err(Issue::Conflict);
        }
        let mut parts = head.split(' ');
        if parts.next() != Some("100644") {
            return Err(Issue::Conflict);
        }
        let id = parts.next().filter(|id| oid(id)).ok_or(Issue::Missing)?;
        if parts.next() != Some(&(n + 1).to_string()) {
            return Err(Issue::Conflict);
        }
        let bytes = x.run(&["cat-file", "blob", id], &[])?;
        if !conflict::supported(&bytes) || conflict::markers(text(&bytes)?) {
            return Err(Issue::Conflict);
        }
        blobs.push(bytes)
    }
    let name = path.ok_or(Issue::Conflict)?;
    let (bytes, unmerged) =
        conflict::merge_text(x.b, &blobs[0], &blobs[1], &blobs[2], &x.b.cancel)?;
    if !conflict::supported(&bytes) {
        return Err(Failure::OutputLimit.into());
    }
    let key = format!("{} {ours} {}", source, text(&data)?);
    let result = if unmerged {
        if let Some(a) = answer(&key) {
            if conflict::markers(a) || !conflict::supported(a.as_bytes()) {
                return Err(Issue::Conflict);
            }
            a.as_bytes()
        } else {
            let result = text(&bytes)?.to_owned();
            let regions = conflict::blocks(&result);
            if regions.is_empty() || regions.len() > 128 {
                return Err(Issue::Conflict);
            }
            return Ok(Err(Pause {
                source: source.into(),
                position,
                path: Some(name.into()),
                sources: blobs
                    .iter()
                    .map(|b| Ok(Arc::new(text(b)?.lines().map(String::from).collect())))
                    .collect::<Result<_>>()?,
                result,
                regions,
                key,
            }));
        }
    } else {
        &bytes
    };
    let blob = x.object(&["hash-object", "-w", "--stdin", "--no-filters"], result)?;
    x.run(
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            "100644",
            &blob,
            name,
        ],
        &[],
    )?;
    Ok(Ok(x.tree()?))
}

/// A user-requested checkpoint. No Git command, path or mutable ref is taken from this file.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    version: u8,
    worktree: String,
    revision: u64,
    pub updated: u64,
    pub plan: Rebase,
    pub selected: usize,
    draft: Option<Answer>,
}
impl Checkpoint {
    pub fn draft(&self, p: &Pause) -> Option<&str> {
        self.draft
            .as_ref()
            .filter(|a| a.key == p.key)
            .map(|a| a.result.as_str())
    }
    pub fn draft_text(&self) -> Option<&str> {
        self.draft.as_ref().map(|v| v.result.as_str())
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}
impl Catalog {
    pub(in crate::mutation) fn session_key(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for path in [
            &self.snap.location.common_dir,
            &self.snap.location.git_dir,
            &self.snap.location.root,
        ] {
            h.update(path.as_os_str().as_encoded_bytes());
            h.update([0]);
        }
        h.finalize().iter().map(|v| format!("{v:02x}")).collect()
    }
    pub fn checkpoint(
        &self,
        plan: Rebase,
        selected: usize,
        revision: u64,
        draft: Option<(&Pause, String)>,
    ) -> Result<Checkpoint> {
        for row in &plan.rows {
            check_message(&row.message)?;
        }
        if selected >= plan.rows.len()
            || plan.rows.len() > 16
            || plan.answers.len() > 16
            || draft
                .as_ref()
                .is_some_and(|(_, s)| !conflict::supported(s.as_bytes()))
        {
            return Err(Failure::Selection.into());
        }
        Ok(Checkpoint {
            version: 1,
            worktree: self.session_key(),
            plan,
            selected,
            revision,
            updated: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| Failure::Recovery)?
                .as_secs(),
            draft: draft.map(|(p, result)| Answer {
                key: p.key.clone(),
                result,
            }),
        })
    }
    pub fn resume(&self, dir: &Path) -> Result<Option<Checkpoint>> {
        let key = self.session_key();
        let path = dir.join(&key);
        if dir.try_exists()? && !fs::symlink_metadata(dir)?.is_dir() {
            return Err(Failure::Recovery.into());
        }
        if !path.try_exists()? {
            return Ok(None);
        }
        let m = fs::symlink_metadata(&path)?;
        if !m.is_file() || m.len() > 3 * 1024 * 1024 {
            return Err(Failure::Recovery.into());
        }
        let mut buf = vec![];
        fs::File::open(path)?
            .take(3 * 1024 * 1024 + 1)
            .read_to_end(&mut buf)?;
        let s: Checkpoint = serde_json::from_slice(&buf).map_err(|_| Failure::Recovery)?;
        if s.version != 1
            || s.worktree != key
            || s.revision == 0
            || s.plan.rows.len() > 16
            || s.selected >= s.plan.rows.len()
            || s.plan.answers.len() > 16
            || s.plan.original.len() != s.plan.rows.len()
            || s.plan
                .rows
                .iter()
                .any(|r| !oid(&r.id) || r.id.len() != 40 || check_message(&r.message).is_err())
            || s.draft
                .as_ref()
                .is_some_and(|a| !conflict::supported(a.result.as_bytes()))
        {
            return Err(Failure::Recovery.into());
        }
        Ok(Some(s))
    }
    /// Caller holds the profile lock. A stale editor cannot replace a newer checkpoint.
    pub fn store_checkpoint(&self, dir: &Path, mut s: Checkpoint, delete: bool) -> Result<u64> {
        let _lease = Lease::take(&self.snap.location)?;
        if s.worktree != self.session_key()
            || self.resume(dir)?.map_or(0, |v| v.revision) != s.revision
        {
            return Err(Failure::Stale.into());
        }
        let path = dir.join(&s.worktree);
        if delete {
            if s.revision > 0 {
                fs::remove_file(path)?
            }
            return Ok(0);
        }
        s.revision = s.revision.checked_add(1).ok_or(Failure::Recovery)?;
        let data = serde_json::to_vec(&s).map_err(|_| Failure::Recovery)?;
        if data.len() > 3 * 1024 * 1024 {
            return Err(Failure::OutputLimit.into());
        }
        if s.revision == 1 && dir.try_exists()? && fs::read_dir(dir)?.take(32).count() == 32 {
            return Err(Failure::Recovery.into());
        }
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
        file.write_all(&data)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|_| Failure::Recovery)?;
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(s.revision)
    }
}
