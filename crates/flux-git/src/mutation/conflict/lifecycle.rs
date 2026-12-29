//! A single ordinary file on both sides. Git owns operation metadata.
use super::*;
use crate::{
    Options,
    advanced::{Record, namespace},
    branches::{Catalog, Issue, Plan, Strategy},
    process::{self, Policy},
};
use std::io::{Seek, Write};
use std::time::UNIX_EPOCH;

fn command(b: &Backend, args: &[&str]) -> std::process::Command {
    let mut cmd = b.cmd(args);
    cmd.env_remove("GIT_INDEX_FILE")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_MERGE_AUTOEDIT", "no");
    cmd
}
fn policy(s: &Snapshot, b: &Backend) -> Result<CommitInfo> {
    let info = CommitInfo::inspect(s, b)?;
    if let Some(e) = info.policy {
        return Err(e);
    }
    if !info.author.valid() || !info.committer.valid() {
        return Err(Failure::Identity);
    }
    let cfg = b.config()?;
    b.check_index_hooks(&cfg)?;
    if cfg.keys().any(|k| {
        k.starts_with("include")
            || k.starts_with("merge.")
            || k.starts_with("rerere.")
            || k.starts_with("submodule.")
            || matches!(
                k.as_str(),
                "core.worktree"
                    | "extensions.worktreeconfig"
                    | "core.attributesfile"
                    | "core.alternaterefscommand"
            )
            || k.ends_with(".mergeoptions")
            || k.ends_with(".mirror")
    }) {
        return Err(Failure::Unsupported);
    }
    let local = b.run(&["config", "--local", "--list", "--name-only"], &[])?;
    if String::from_utf8_lossy(&local)
        .lines()
        .any(|k| k.starts_with("filter.") || k == "core.splitindex")
    {
        return Err(Failure::Unsupported);
    }
    for p in [
        "hooks/pre-merge-commit",
        "hooks/post-merge",
        "hooks/post-checkout",
        "rr-cache",
        "info/attributes",
        "objects/info/alternates",
        "shallow",
        "config.lock",
    ] {
        if b.loc.common_dir.join(p).try_exists()? {
            return Err(Failure::Unsupported);
        }
    }
    for p in [
        "index.lock",
        "HEAD.lock",
        "sequencer",
        "MERGE_AUTOSTASH",
        "rebase-merge",
        "rebase-apply",
        "BISECT_START",
    ] {
        if b.loc.git_dir.join(p).try_exists()? {
            return Err(Failure::Busy);
        }
    }
    Ok(info)
}
fn hex(data: impl AsRef<[u8]>) -> String {
    Sha256::digest(data)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}
fn digest(w: &Workspace, c: &Cancel) -> Result<String> {
    let mut data = vec![];
    for v in &w.state.0 {
        data.extend(v.unwrap_or_default())
    }
    data.extend(w.snap.index_stamp.ok_or(Failure::Stale)?);
    for path in w.files.keys() {
        let d = index::disk(&w.snap.location, path, c)?;
        data.extend(d.mode.to_le_bytes());
        data.extend(Sha256::digest(&d.bytes))
    }
    Ok(hex(data))
}
fn rename(b: &Backend, old: &str, new: &str, saved: &str) -> Result<()> {
    b.run(
        &["update-ref", "--no-deref", "--stdin"],
        format!("create {new} {saved}\ndelete {old} {saved}\n").as_bytes(),
    )
    .map_err(|_| Failure::Unknown)?;
    Ok(())
}
fn snapshot(b: &Backend) -> Result<Arc<Snapshot>> {
    let s = Repository::open(&b.loc.root, &b.cancel)?.snapshot(0, Options::default(), &b.cancel)?;
    if s.location.as_ref() != b.loc {
        return Err(Failure::Stale);
    }
    Ok(s.into())
}
fn identity(cmd: &mut std::process::Command, info: &CommitInfo) {
    cmd.env("GIT_COMMITTER_NAME", &info.committer.name)
        .env("GIT_COMMITTER_EMAIL", &info.committer.email);
}
fn tip(s: &Snapshot) -> Result<&str> {
    let id = &s.metadata.head.commit().ok_or(Failure::Operation)?.id.0;
    if id.len() != 40 || s.metadata.head.branch().is_none() {
        return Err(Failure::Unsupported);
    }
    Ok(id)
}
impl Catalog {
    pub fn start_merge(&self, p: &Plan, c: &Cancel) -> std::result::Result<(), Issue> {
        let s = self.snapshot();
        let _lease = Lease::take(&s.location)?;
        let b = Backend::new(s, c)?;
        let info = policy(s, &b)?;
        let r = p.relationship();
        if p.strategy() != Strategy::Conflicts
            || p.paths().len() != 1
            || self.preview(p.source_name(), c)? != *p
            || tip(s)? != r.left
        {
            return Err(Failure::Stale.into());
        }
        let path = &p.paths()[0];
        for id in [&r.left, &r.right] {
            let diff = b.run(
                &[
                    "diff-tree",
                    "-r",
                    "--no-renames",
                    "--no-commit-id",
                    "--name-only",
                    "-z",
                    &r.bases[0],
                    id,
                    "--",
                ],
                &[],
            )?;
            if diff != format!("{path}\0").as_bytes() {
                return Err(Failure::Unsupported.into());
            }
        }
        for id in [&r.left, &r.right, &r.bases[0]] {
            let listing = b.run(&["ls-tree", "-z", id, "--", path], &[])?;
            if !listing.starts_with(b"100644 blob ") {
                return Err(Failure::Unsupported.into());
            }
        }
        if self.records(c)?.len() >= 32 {
            return Err(Issue::RecoveryFull);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::Recovery)?
            .as_nanos();
        let pending = format!("{}{now}-Merge-pending-{}", namespace(&b), r.right);
        c.check()?;
        let b = Backend::new(s, &Cancel::default())?;
        b.run(
            &[
                "update-ref",
                "--no-deref",
                &pending,
                &r.left,
                &"0".repeat(40),
            ],
            &[],
        )
        .map_err(|_| Issue::Uncertain)?;
        let mut cmd = command(
            &b,
            &[
                "merge",
                "--no-commit",
                "--no-ff",
                "--no-edit",
                "--no-autostash",
                "--no-overwrite-ignore",
                "--no-stat",
                &r.right,
            ],
        );
        identity(&mut cmd, &info);
        if !matches!(
            process::run(&mut cmd, Policy::Index, &b.cancel),
            Err(Error::Command(Some(1)))
        ) {
            return Err(Issue::Uncertain);
        }
        let verify = || -> Result<()> {
            let w = Workspace::inspect(snapshot(&b)?, &b.cancel)?;
            if w.operation() != Some(Operation::Merge)
                || tip(&w.snap)? != r.left
                || w.files.len() != 1
                || !w.files.contains_key(Path::new(path))
                || fs::read(b.loc.git_dir.join("MERGE_HEAD"))?.trim_ascii() != r.right.as_bytes()
            {
                return Err(Failure::Unknown);
            }
            rename(
                &b,
                &pending,
                &format!("{pending}-{}", digest(&w, &b.cancel)?),
                &r.left,
            )
        };
        verify().map_err(|_| Issue::Uncertain)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Continue,
    Abort,
}
#[derive(PartialEq, Eq)]
pub struct Review {
    pub operation: Operation,
    pub head: String,
    pub source: String,
    pub paths: Vec<PathBuf>,
    pub tree: String,
    pub author: String,
    record: Option<Record>,
    identity: CommitInfo,
    action: Finish,
}
impl Workspace {
    pub fn review(&self, action: Finish, c: &Cancel) -> Result<Review> {
        let s = &self.snap;
        if state(s, c)? != self.state {
            return Err(Failure::Stale);
        }
        let b = Backend::new(s, c)?;
        let info = policy(s, &b)?;
        let head = tip(s)?.to_owned();
        let op = self.operation().ok_or(Failure::Operation)?;
        let mut sources = vec![];
        for (kind, file) in [
            (Operation::Merge, "MERGE_HEAD"),
            (Operation::CherryPick, "CHERRY_PICK_HEAD"),
            (Operation::Revert, "REVERT_HEAD"),
        ] {
            let path = b.loc.git_dir.join(file);
            if path.try_exists()? {
                let bytes = fs::read(path)?;
                let id = std::str::from_utf8(bytes.trim_ascii()).map_err(|_| Failure::Operation)?;
                if id.len() != 40 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return Err(Failure::Operation);
                }
                sources.push((kind, id.to_owned()))
            }
        }
        let [(kind, source)] = sources.as_slice() else {
            return Err(Failure::Operation);
        };
        if *kind != op {
            return Err(Failure::Operation);
        }
        let cat = Catalog::inspect(s.clone(), c).map_err(|_| Failure::Stale)?;
        let detail = cat.detail(source, c).map_err(|_| Failure::Unsupported)?;
        if op != Operation::Merge && detail.parents.len() != 1 {
            return Err(Failure::Unsupported);
        }
        let records = cat.records(c).map_err(|_| Failure::Recovery)?;
        let record = records
            .iter()
            .find(|r| {
                r.operation == format!("{op:?}")
                    && r.outcome == "pending"
                    && r.saved == head
                    && r.target == *source
            })
            .cloned();
        if record.is_none() && records.len() >= 32 {
            return Err(Failure::Recovery);
        }
        let changes = s
            .status
            .as_ref()
            .and_then(|v| v.files.as_ref())
            .ok_or(Failure::Unsupported)?;
        let paths = changes.iter().map(|v| v.path.clone()).collect::<Vec<_>>();
        if paths.is_empty() || paths.len() > 128 {
            return Err(Failure::Selection);
        }
        let tree = match action {
            Finish::Abort => {
                let r = record.as_ref().ok_or(Failure::Operation)?;
                if self.files.len() != 1
                    || paths.len() != 1
                    || !self.files.contains_key(&paths[0])
                    || !r.reference.ends_with(&format!("-{}", digest(self, c)?))
                    || op == Operation::Merge
                        && fs::read(b.loc.git_dir.join("ORIG_HEAD"))?.trim_ascii()
                            != head.as_bytes()
                {
                    return Err(Failure::Stale);
                }
                String::new()
            }
            Finish::Continue => {
                if !self.files.is_empty()
                    || changes.iter().any(|v| v.worktree != crate::Change::Clean)
                {
                    return Err(Failure::Operation);
                }
                let convert = |e| match e {
                    Issue::Local(f) => f,
                    _ => Failure::Git,
                };
                let sandbox = crate::advanced::Sandbox::new(&b, true).map_err(convert)?;
                let tree = sandbox.tree().map_err(convert)?;
                let mut names = Vec::new();
                for row in sandbox
                    .run(&["ls-tree", "-rz", &tree], &[])
                    .map_err(convert)?
                    .split(|v| *v == 0)
                    .filter(|v| !v.is_empty())
                {
                    if !row.starts_with(b"100644 blob ") && !row.starts_with(b"100755 blob ") {
                        return Err(Failure::Unsupported);
                    }
                    let name = std::str::from_utf8(row)
                        .map_err(|_| Failure::Unsupported)?
                        .split_once('\t')
                        .ok_or(Failure::Git)?
                        .1;
                    if name.split('/').any(|v| {
                        v.eq_ignore_ascii_case(".gitattributes")
                            || v.eq_ignore_ascii_case(".gitmodules")
                    }) {
                        return Err(Failure::Unsupported);
                    }
                    names.push(PathBuf::from(name));
                }
                b.attrs(&names, true)?;
                tree
            }
        };
        remote::pull::trees(&b, &[&head, source]).map_err(|_| Failure::Unsupported)?;
        let fresh = snapshot(&b)?;
        if fresh.status.as_ref().and_then(|v| v.files.as_ref()) != Some(changes)
            || state(s, c)? != self.state
        {
            return Err(Failure::Stale);
        }
        let author = if op == Operation::CherryPick {
            detail.author
        } else {
            format!("{} <{}>", info.author.name, info.author.email)
        };
        Ok(Review {
            operation: op,
            head,
            source: source.clone(),
            paths,
            tree,
            author,
            record,
            identity: info,
            action,
        })
    }
    pub fn finish(&self, p: &Review, message: &str, c: &Cancel) -> Result<()> {
        let s = &self.snap;
        let _lease = Lease::take(&s.location)?;
        if self.review(p.action, c)? != *p {
            return Err(Failure::Stale);
        }
        let b = Backend::new(s, &Cancel::default())?;
        let mut cmd = if p.action == Finish::Abort {
            command(
                &b,
                &[
                    match p.operation {
                        Operation::Merge => "merge",
                        Operation::CherryPick => "cherry-pick",
                        Operation::Revert => "revert",
                        _ => return Err(Failure::Operation),
                    },
                    "--abort",
                ],
            )
        } else {
            if message.trim().is_empty() || message.contains('\0') || message.len() > 65536 {
                return Err(Failure::Message);
            }
            let mut input = tempfile::tempfile()?;
            input.write_all(message.as_bytes())?;
            input.rewind()?;
            let mut cmd = command(&b, &["commit", "--cleanup=verbatim", "-F", "-"]);
            cmd.stdin(input);
            identity(&mut cmd, &p.identity);
            if p.operation != Operation::CherryPick {
                cmd.env("GIT_AUTHOR_NAME", &p.identity.author.name)
                    .env("GIT_AUTHOR_EMAIL", &p.identity.author.email);
            }
            cmd
        };
        c.check()?;
        let reference = if let Some(r) = &p.record {
            r.reference.clone()
        } else {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| Failure::Recovery)?
                .as_nanos();
            let name = format!(
                "{}{now}-{:?}-pending-{}",
                namespace(&b),
                p.operation,
                p.source
            );
            b.run(
                &["update-ref", "--no-deref", &name, &p.head, &"0".repeat(40)],
                &[],
            )
            .map_err(|_| Failure::Unknown)?;
            name
        };
        let run = || -> Result<()> {
            if state(s, &b.cancel)? != self.state {
                return Err(Failure::Stale);
            }
            process::run(&mut cmd, Policy::Commit, &b.cancel)?;
            let fresh = snapshot(&b)?;
            let id = tip(&fresh)?.to_owned();
            if fresh.metadata.operation.is_some()
                || fresh.metadata.head.branch() != s.metadata.head.branch()
                || !fresh.status.as_ref().is_some_and(|v| v.summary.clean())
            {
                return Err(Failure::Unknown);
            }
            if p.action == Finish::Abort {
                if id != p.head {
                    return Err(Failure::Unknown);
                }
            } else {
                let cat = Catalog::inspect(fresh, &b.cancel).map_err(|_| Failure::Unknown)?;
                let d = cat.detail(&id, &b.cancel).map_err(|_| Failure::Unknown)?;
                let mut parents = vec![p.head.clone()];
                if p.operation == Operation::Merge {
                    parents.push(p.source.clone())
                }
                if d.tree != p.tree || d.parents != parents || !d.author.starts_with(&p.author) {
                    return Err(Failure::Unknown);
                }
            }
            let start = reference
                .strip_prefix(&namespace(&b))
                .and_then(|v| v.split('-').next())
                .ok_or(Failure::Unknown)?;
            let label = if p.action == Finish::Abort {
                format!("Abort{:?}", p.operation)
            } else {
                format!("{:?}", p.operation)
            };
            rename(
                &b,
                &reference,
                &format!("{}{start}-{label}-complete-{id}", namespace(&b)),
                &p.head,
            )
        };
        let mut run = run;
        run().map_err(|_| Failure::Unknown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manual {
    CherryPick,
    Revert,
    Stash,
}
#[derive(PartialEq, Eq)]
pub struct ManualPlan {
    kind: Manual,
    source: String,
    path: String,
    head: String,
    identity: CommitInfo,
}
impl ManualPlan {
    pub fn kind(&self) -> Manual {
        self.kind
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn head(&self) -> &str {
        &self.head
    }
    pub fn path(&self) -> &str {
        &self.path
    }
}
impl Catalog {
    /// Limit intentional stops to a single competing edit at the same line.
    pub fn manual(
        &self,
        kind: Manual,
        source: &str,
        c: &Cancel,
    ) -> std::result::Result<ManualPlan, Issue> {
        let s = self.snapshot();
        let b = Backend::new(s, c)?;
        self.fresh(&b)?;
        let identity = policy(s, &b)?;
        if source.len() != 40 || !source.bytes().all(|v| v.is_ascii_hexdigit()) {
            return Err(Issue::Missing);
        }
        remote::pull::clean(s, &b)?;
        let head = tip(s)?;
        let d = self.detail(source, c)?;
        let (base, incoming) = match kind {
            Manual::Stash => {
                let stash = self.stash(source, c)?;
                if stash.extra.is_some()
                    || self.detail(&stash.index, c)?.tree != self.detail(&stash.base, c)?.tree
                    || !self
                        .movements("refs/stash", c)?
                        .rows
                        .iter()
                        .any(|r| r.id == source)
                {
                    return Err(Failure::Unsupported.into());
                }
                (stash.base, source.to_owned())
            }
            _ => {
                let [parent] = d.parents.as_slice() else {
                    return Err(Failure::Unsupported.into());
                };
                if kind == Manual::CherryPick {
                    (parent.clone(), source.into())
                } else {
                    (source.into(), parent.clone())
                }
            }
        };
        remote::pull::trees(&b, &[head, &base, &incoming])?;
        let diff = |id: &str| {
            b.run(
                &[
                    "diff-tree",
                    "-r",
                    "--no-renames",
                    "--no-commit-id",
                    "--name-only",
                    "-z",
                    &base,
                    id,
                    "--",
                ],
                &[],
            )
        };
        let paths = diff(&incoming)?;
        if paths != diff(head)? || paths.iter().filter(|v| **v == 0).count() != 1 {
            return Err(Failure::Unsupported.into());
        }
        let path =
            std::str::from_utf8(&paths[..paths.len() - 1]).map_err(|_| Failure::Unsupported)?;
        backend::raw(Path::new(path))?;
        let lines = |id: &str| -> Result<Vec<String>> {
            let row = b.run(&["ls-tree", "-z", id, "--", path], &[])?;
            let id = std::str::from_utf8(
                row.strip_prefix(b"100644 blob ")
                    .and_then(|v| v.get(..40))
                    .ok_or(Failure::Unsupported)?,
            )
            .map_err(|_| Failure::Git)?;
            let data = b.run(&["cat-file", "blob", id], &[])?;
            if !document::supported(&data) || !data.ends_with(b"\n") {
                return Err(Failure::Unsupported);
            }
            let text = std::str::from_utf8(&data).map_err(|_| Failure::Unsupported)?;
            if markers(text) {
                return Err(Failure::Unsupported);
            }
            Ok(text.lines().map(str::to_owned).collect())
        };
        let original = lines(&base)?;
        let current = lines(head)?;
        let next = lines(&incoming)?;
        if current.len() != original.len() || current.len() != next.len() || current == next {
            return Err(Failure::Unsupported.into());
        }
        let changed = |v: &[String]| {
            v.iter()
                .zip(&original)
                .enumerate()
                .filter_map(|(i, (a, b))| (a != b).then_some(i))
                .collect::<Vec<_>>()
        };
        if changed(&current).len() != 1 || changed(&current) != changed(&next) {
            return Err(Failure::Unsupported.into());
        }
        if self.records(c)?.len() >= 32 {
            return Err(Issue::RecoveryFull);
        }
        self.fresh(&b)?;
        Ok(ManualPlan {
            kind,
            source: source.into(),
            head: head.into(),
            path: path.into(),
            identity,
        })
    }
    pub fn start_manual(&self, p: &ManualPlan, c: &Cancel) -> std::result::Result<(), Issue> {
        let s = self.snapshot();
        let _lease = Lease::take(&s.location)?;
        if self.manual(p.kind, &p.source, c)? != *p {
            return Err(Failure::Stale.into());
        }
        let b = Backend::new(s, &Cancel::default())?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::Recovery)?
            .as_nanos();
        let pending = format!("{}{now}-{:?}-pending-{}", namespace(&b), p.kind, p.source);
        let saved = if p.kind == Manual::Stash {
            &p.source
        } else {
            &p.head
        };
        c.check()?;
        b.run(
            &["update-ref", "--no-deref", &pending, saved, &"0".repeat(40)],
            &[],
        )
        .map_err(|_| Issue::Uncertain)?;
        let (mut cmd, op) = match p.kind {
            Manual::CherryPick => (
                command(&b, &["cherry-pick", "--no-edit", &p.source]),
                Some(Operation::CherryPick),
            ),
            Manual::Revert => (
                command(&b, &["revert", "--no-edit", &p.source]),
                Some(Operation::Revert),
            ),
            Manual::Stash => (command(&b, &["stash", "apply", &p.source]), None),
        };
        identity(&mut cmd, &p.identity);
        if !matches!(
            process::run(&mut cmd, Policy::Commit, &b.cancel),
            Err(Error::Command(Some(1)))
        ) {
            return Err(Issue::Uncertain);
        }
        let verify = || -> Result<()> {
            let w = Workspace::inspect(snapshot(&b)?, &b.cancel)?;
            if w.operation() != op
                || tip(&w.snap)? != p.head
                || w.files.len() != 1
                || !w.files.contains_key(Path::new(&p.path))
            {
                return Err(Failure::Unknown);
            }
            rename(
                &b,
                &pending,
                &format!(
                    "{pending}-{}",
                    if p.kind == Manual::Stash {
                        stash_key(&w)?
                    } else {
                        digest(&w, &b.cancel)?
                    }
                ),
                saved,
            )
        };
        verify().map_err(|_| Issue::Uncertain)
    }
}

fn stash_key(w: &Workspace) -> Result<String> {
    let mut bytes = tip(&w.snap)?.as_bytes().to_vec();
    for (path, stages) in &w.files {
        bytes.extend(backend::raw(path)?);
        bytes.push(0);
        for entry in &stages.0 {
            if let Some(v) = entry {
                bytes.extend(v.mode.to_le_bytes());
                bytes.extend(v.id.as_bytes())
            }
            bytes.push(0)
        }
    }
    Ok(hex(bytes))
}
impl Workspace {
    pub(super) fn pending_stash(&self, c: &Cancel) -> Result<Option<Record>> {
        if self.operation().is_some() || self.files.len() != 1 || tip(&self.snap).is_err() {
            return Ok(None);
        }
        let cat = Catalog::inspect(self.snap.clone(), c).map_err(|_| Failure::Stale)?;
        let suffix = format!("-{}", stash_key(self)?);
        let mut matches = cat
            .records(c)
            .map_err(|_| Failure::Recovery)?
            .into_iter()
            .filter(|r| {
                r.operation == "Stash"
                    && r.outcome == "pending"
                    && r.reference.ends_with(&suffix)
                    && r.target == r.saved
            });
        let record = matches.next();
        Ok(if matches.next().is_none() {
            record
        } else {
            None
        })
    }
    pub fn stash_source(&self) -> Option<&str> {
        self.stash.as_ref().map(|r| r.saved.as_str())
    }
    pub(super) fn complete_stash(&self, b: &Backend) -> Result<()> {
        if let Some(r) = &self.stash {
            let new = format!(
                "{}{}-StashResolution-complete-{}",
                namespace(b),
                r.started,
                tip(&self.snap)?
            );
            rename(b, &r.reference, &new, &r.saved)?;
        }
        Ok(())
    }
}
