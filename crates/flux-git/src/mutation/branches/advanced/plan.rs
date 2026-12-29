use super::*;

#[derive(Clone, PartialEq, Eq)]
pub enum Request {
    Save { message: String, untracked: bool },
    Apply { id: String, index: bool, pop: bool },
    Drop(String),
    Rebase(Box<Rebase>),
    Pick(Vec<String>),
    Revert(Vec<String>),
    Soft(String),
    Mixed(String),
}
impl Request {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Save { .. } => "Stash",
            Self::Apply { pop: true, .. } => "Pop",
            Self::Apply { .. } => "Apply",
            Self::Drop(_) => "Drop",
            Self::Rebase(_) => "Rebase",
            Self::Pick(_) => "CherryPick",
            Self::Revert(_) => "Revert",
            Self::Soft(_) => "SoftReset",
            Self::Mixed(_) => "MixedReset",
        }
    }
}
#[derive(PartialEq, Eq)]
pub struct Preview {
    mapping: Vec<(String, Option<String>)>,
    pub(super) stop: Option<Pause>,
    worktree: PathBuf,
    pub(super) request: Request,
    pub(super) branch: String,
    pub(super) old: String,
    pub(super) before: String,
    pub(super) after: String,
    pub(super) index: String,
    pub(super) stash_tip: Option<String>,
    pub(super) identity: CommitInfo,
    pub(super) steps: Vec<Step>,
    pub(super) paths: Vec<String>,
    pub(super) time: u64,
}
impl Preview {
    pub fn mapping(&self) -> &[(String, Option<String>)] {
        &self.mapping
    }
    pub fn pause(&self) -> Option<&Pause> {
        self.stop.as_ref()
    }
    pub fn request(&self) -> &Request {
        &self.request
    }
    pub fn branch(&self) -> &str {
        &self.branch
    }
    pub fn head(&self) -> &str {
        &self.old
    }
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
    pub fn identity(&self) -> &CommitInfo {
        &self.identity
    }
    pub fn result_tree(&self) -> &str {
        &self.after
    }
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
}
#[derive(PartialEq, Eq)]
pub struct Step {
    pub id: String,
    pub tree: String,
    pub message: String,
    pub author: String,
}

// A preview's writes (including write-tree and synthetic parents) never reach the repository.
pub(in crate::mutation) struct Sandbox<'a, 'b> {
    pub b: &'a Backend<'b>,
    objects: Option<tempfile::TempDir>,
}
impl<'a, 'b> Sandbox<'a, 'b> {
    pub fn new(b: &'a Backend<'b>, preview: bool) -> Result<Self> {
        Ok(Self {
            b,
            objects: if preview {
                Some(tempfile::tempdir_in(
                    b.index.parent().ok_or(Failure::Unsupported)?,
                )?)
            } else {
                None
            },
        })
    }
    pub fn cmd(&self, args: &[&str]) -> Result<Command> {
        let mut cmd = self.b.cmd(args);
        cmd.env("GIT_CONFIG_NOSYSTEM", "1").env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
        if let Some(d) = &self.objects {
            cmd.env("GIT_OBJECT_DIRECTORY", d.path()).env(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                std::env::join_paths([self.b.loc.common_dir.join("objects")])
                    .map_err(|_| Failure::Unsupported)?,
            );
        }
        Ok(cmd)
    }
    pub fn run(&self, args: &[&str], input: &[u8]) -> Result<Vec<u8>> {
        let mut cmd = self.cmd(args)?;
        if !input.is_empty() {
            let mut f = tempfile::tempfile()?;
            f.write_all(input)?;
            f.rewind()?;
            cmd.stdin(f);
        }
        Ok(process::run(&mut cmd, Policy::Commit, &self.b.cancel)?)
    }
    pub fn object(&self, args: &[&str], input: &[u8]) -> Result<String> {
        let v = self.run(args, input)?;
        let id = text(&v)?.trim();
        if !oid(id) || id.len() != 40 {
            return Err(Issue::Missing);
        }
        Ok(id.into())
    }
    pub fn tree(&self) -> Result<String> {
        self.object(&["write-tree"], &[])
    }
    fn names(&self, args: &[&str]) -> Result<Vec<String>> {
        let bytes = self.run(args, &[])?;
        bytes
            .split(|v| *v == 0)
            .filter(|v| !v.is_empty())
            .map(|v| {
                let name = text(v)?;
                crate::diff::endpoints::validate(Path::new(name))?;
                Ok(name.into())
            })
            .collect()
    }
    pub(super) fn changed(&self, left: &str, right: &str) -> Result<Vec<String>> {
        self.names(&[
            "diff-tree",
            "--no-commit-id",
            "-r",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--name-only",
            "-z",
            left,
            right,
            "--",
        ])
    }
    fn add_files(&self, paths: &[String]) -> Result<()> {
        let mut entries = vec![];
        let mut total = 0;
        for path in paths {
            let f = super::super::super::index::disk(self.b.loc, Path::new(path), &self.b.cancel)?;
            total += f.bytes.len();
            if total > 64 * 1024 * 1024 {
                return Err(Failure::OutputLimit.into());
            }
            let id = match f.mode {
                0 => "0".repeat(40),
                0o100644 | 0o100755 => {
                    self.object(&["hash-object", "--no-filters", "-w", "--stdin"], &f.bytes)?
                }
                _ => return Err(Failure::Unsupported.into()),
            };
            write!(entries, "{:o} {id}\t{path}\0", f.mode)?;
        }
        if !entries.is_empty() {
            self.run(&["update-index", "-z", "--index-info"], &entries)?;
        }
        Ok(())
    }
    pub(super) fn merge(&self, base: &str, ours: &str, theirs: &str) -> Result<String> {
        self.run(&["read-tree", ours], &[])?;
        self.run(
            &["read-tree", "-i", "-m", "--aggressive", base, ours, theirs],
            &[],
        )?;
        if !self.run(&["ls-files", "--unmerged", "-z"], &[])?.is_empty() {
            return Err(Issue::Conflict);
        }
        self.tree()
    }
}
impl Catalog {
    pub fn prepare(&self, request: Request, c: &Cancel) -> Result<Preview> {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Failure::Unknown)?
            .as_secs();
        let b = Backend::new(&self.snap, c)?;
        self.calculate(&Sandbox::new(&b, true)?, request, time)
    }
    pub(super) fn calculate(&self, x: &Sandbox, request: Request, time: u64) -> Result<Preview> {
        let b = x.b;
        self.fresh(b)?;
        let c = &b.cancel;
        let cfg = b.config()?;
        let local = b.run(&["config", "--local", "--name-only", "--list"], &[])?;
        if text(&local)?
            .lines()
            .any(|k| k.starts_with("filter.") || k == "core.splitindex")
        {
            return Err(Failure::Unsupported.into());
        }
        if self.records(c)?.len() >= 32 {
            return Err(Issue::RecoveryFull);
        }
        if cfg.iter().any(|(k, v)| {
            k.ends_with(".mirror")
                || k.ends_with(".push") && v.contains('*')
                || k == "core.filemode" && v == "false" && !cfg!(windows)
        }) {
            return Err(Failure::Unsupported.into());
        }
        let staged = |mode: &str| {
            x.names(&[
                "diff",
                "--cached",
                "--no-ext-diff",
                "--no-textconv",
                "--name-only",
                "-z",
                mode,
                "HEAD",
                "--",
            ])
        };
        if staged("--ita-visible-in-index")? != staged("--ita-invisible-in-index")? {
            return Err(Failure::Unsupported.into());
        }
        if cfg.keys().any(|k| {
            k == "core.worktree"
                || k.starts_with("merge.")
                || k.starts_with("submodule.")
                || matches!(
                    k.as_str(),
                    "core.attributesfile"
                        | "core.ignorestat"
                        | "core.sparsecheckout"
                        | "core.symlinks"
                )
        }) || [
            "shallow",
            "objects/info/alternates",
            "info/attributes",
            "info/grafts",
        ]
        .iter()
        .any(|p| b.loc.common_dir.join(p).exists())
            || b.loc.common_dir.join("objects").is_symlink()
            || b.loc.git_dir.join("HEAD.lock").exists()
        {
            return Err(Failure::Unsupported.into());
        }
        let head = self.head().filter(|e| e.local()).ok_or(Issue::Missing)?;
        let old = head.tip.clone();
        let occupancy = b.run(&["worktree", "list", "--porcelain", "-z"], &[])?;
        if occupancy
            .split(|b| *b == 0)
            .filter(|v| v.strip_prefix(b"branch ") == Some(head.reference.as_bytes()))
            .count()
            != 1
        {
            return Err(Issue::Occupied);
        }
        let identity = CommitInfo::read(&self.snap, c)?;
        if let Some(e) = identity.policy {
            return Err(e.into());
        }
        if !identity.committer.valid() || !identity.author.valid() {
            return Err(Failure::Identity.into());
        }
        let listing = x.run(&["ls-files", "-v", "-z"], &[])?;
        if listing
            .split(|v| *v == 0)
            .any(|v| !v.is_empty() && !v.starts_with(b"H "))
        {
            return Err(Failure::Unsupported.into());
        }
        if !x
            .names(&[
                "ls-files",
                "--others",
                "--exclude-standard",
                "--",
                ".gitattributes",
            ])?
            .is_empty()
        {
            return Err(Failure::Unsupported.into());
        }
        let initial = x.tree()?;
        remote::pull::trees(b, &[&old])?;
        let mut indexed = vec![];
        for item in x
            .run(&["ls-files", "--stage", "-z"], &[])?
            .split(|v| *v == 0)
            .filter(|v| !v.is_empty())
        {
            if !item.starts_with(b"100644 ") && !item.starts_with(b"100755 ") {
                return Err(Failure::Unsupported.into());
            }
            let (_, name) = text(item)?.split_once('\t').ok_or(Issue::History)?;
            if name.split('/').any(|v| {
                v.eq_ignore_ascii_case(".gitattributes") || v.eq_ignore_ascii_case(".gitmodules")
            }) {
                return Err(Failure::Unsupported.into());
            }
            indexed.push(PathBuf::from(name))
        }
        b.attrs(&indexed, true)?;
        let head_tree = self.detail(&old, c)?.tree;
        let mut before = head_tree.clone();
        let mut after = head_tree.clone();
        let mut index = initial.clone();
        let mut steps = vec![];
        let mut paths = vec![];
        let mut stash_tip = None;
        if matches!(
            request,
            Request::Save { .. } | Request::Apply { .. } | Request::Drop(_)
        ) {
            let log = self.movements("refs/stash", c)?;
            stash_tip = log.rows.first().map(|e| e.id.clone());
            let actual = b.run(
                &[
                    "for-each-ref",
                    "--format=%(objectname)%(symref)",
                    "refs/stash",
                ],
                &[],
            )?;
            if text(&actual)?.trim() != stash_tip.as_deref().unwrap_or("") {
                return Err(Failure::Stale.into());
            }
            if let Request::Apply { id, .. } | Request::Drop(id) = &request {
                if !log.rows.iter().any(|r| &r.id == id) {
                    return Err(Failure::Stale.into());
                }
                if matches!(request, Request::Drop(_) | Request::Apply { pop: true, .. })
                    && (log.truncated || log.rows.len() != 1)
                {
                    return Err(Issue::StashStack);
                }
            }
        }
        let check = |id: &str| -> Result<()> {
            if id.len() != 40 || !oid(id) {
                return Err(Issue::Missing);
            }
            self.resolve(b, id)?;
            remote::pull::trees(b, &[id])?;
            Ok(())
        };
        let mut stop = None;
        match &request {
            Request::Save { message, untracked } => {
                if message.contains(char::is_control) || message.len() > 512 {
                    return Err(Failure::Message.into());
                }
                let dirty = x.names(&[
                    "diff-files",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--name-only",
                    "-z",
                    "--",
                ])?;
                let extra = if *untracked {
                    x.names(&["ls-files", "--others", "--exclude-standard", "-z"])?
                } else {
                    vec![]
                };
                // A staged deletion can leave an ignored or untracked replacement.
                // Never let restoring the HEAD tree consume that replacement.
                for name in x.names(&[
                    "diff",
                    "--cached",
                    "--diff-filter=D",
                    "--no-renames",
                    "--name-only",
                    "-z",
                    "HEAD",
                    "--",
                ])? {
                    if fs::symlink_metadata(b.loc.root.join(&name)).is_ok() {
                        return Err(Issue::Collision);
                    }
                }
                let names: Vec<PathBuf> = dirty.iter().chain(&extra).map(PathBuf::from).collect();
                if names.len() > 512
                    || names.iter().any(|p| {
                        p.components().any(|v| {
                            matches!(
                                v.as_os_str().to_str(),
                                Some(".gitattributes" | ".gitmodules")
                            )
                        })
                    })
                {
                    return Err(Failure::Unsupported.into());
                }
                b.attrs(&names, true)?;
                x.add_files(&dirty)?;
                let working = x.tree()?;
                if initial == head_tree && working == head_tree && extra.is_empty() {
                    return Err(Failure::Empty.into());
                }
                steps.push(Step {
                    id: old.clone(),
                    tree: initial.clone(),
                    message: "Index snapshot".into(),
                    author: String::new(),
                });
                if !extra.is_empty() {
                    x.run(&["read-tree", "--empty"], &[])?;
                    x.add_files(&extra)?;
                    steps.push(Step {
                        id: old.clone(),
                        tree: x.tree()?,
                        message: "Untracked files".into(),
                        author: String::new(),
                    });
                    x.run(&["read-tree", &working], &[])?;
                    x.add_files(&extra)?;
                }
                before = x.tree()?;
                index = head_tree.clone();
                steps.push(Step {
                    id: old.clone(),
                    tree: working,
                    message: if message.trim().is_empty() {
                        "Flux stash".into()
                    } else {
                        message.clone()
                    },
                    author: String::new(),
                });
                paths = x.changed(&initial, &head_tree)?;
                paths.extend(x.changed(&before, &initial)?);
            }
            Request::Drop(id) => {
                let s = self.stash(id, c)?;
                paths = x.changed(&s.base, id)?;
                if let Some(extra) = s.extra {
                    paths.extend(x.names(&["ls-tree", "-rz", "--name-only", &extra])?)
                }
            }
            Request::Apply {
                id, index: restore, ..
            } => {
                remote::pull::clean(&self.snap, b)?;
                let s = self.stash(id, c)?;
                if s.base != old {
                    return Err(Issue::Conflict);
                }
                check(id)?;
                check(&s.index)?;
                after = self.detail(id, c)?.tree;
                if let Some(extra) = s.extra {
                    check(&extra)?;
                    let empty = x.object(&["mktree"], &[])?;
                    after = x.merge(&empty, &after, &extra)?;
                    let untracked = x
                        .names(&["ls-tree", "-rz", "--name-only", &extra])?
                        .into_iter()
                        .map(|v| v.to_lowercase())
                        .collect::<HashSet<_>>();
                    for tree in [&old, &s.index] {
                        if x.names(&["ls-tree", "-rz", "--name-only", tree])?
                            .iter()
                            .any(|path| untracked.contains(&path.to_lowercase()))
                        {
                            return Err(Issue::Conflict);
                        }
                    }
                    let mut seen = HashSet::new();
                    for path in x
                        .names(&["ls-tree", "-rz", "--name-only", id])?
                        .into_iter()
                        .chain(x.names(&["ls-tree", "-rz", "--name-only", &extra])?)
                    {
                        if !seen.insert(path.to_lowercase()) {
                            return Err(Issue::Conflict);
                        }
                    }
                }
                if *restore {
                    index = self.detail(&s.index, c)?.tree
                }
                paths = x.changed(&before, &after)?;
                paths.extend(x.changed(&index, &head_tree)?);
                if paths.is_empty() {
                    return Err(Failure::Empty.into());
                }
            }
            Request::Soft(id) | Request::Mixed(id) => {
                check(id)?;
                if id == &old {
                    return Err(Failure::Empty.into());
                }
                if matches!(request, Request::Mixed(_)) {
                    if initial != head_tree {
                        return Err(Issue::Dirty);
                    }
                    index = self.detail(id, c)?.tree;
                }
                after = self.detail(id, c)?.tree;
                paths = x.changed(&old, id)?;
            }
            Request::Rebase(plan) => {
                remote::pull::clean(&self.snap, b)?;
                let replay = self.replay(x, plan)?;
                after = replay.tree;
                index = after.clone();
                steps = replay.steps;
                stop = replay.pause;
                paths = x.changed(&old, &after)?;
            }
            Request::Pick(ids) | Request::Revert(ids) => {
                if ids.is_empty()
                    || ids.len() > 16
                    || ids.iter().collect::<HashSet<_>>().len() != ids.len()
                {
                    return Err(Failure::Selection.into());
                }
                remote::pull::clean(&self.snap, b)?;
                for id in ids {
                    check(id)?;
                    let d = self.detail(id, c)?;
                    let parent = match d.parents.as_slice() {
                        [p] => {
                            check(p)?;
                            self.detail(p, c)?.tree
                        }
                        [] => x.object(&["mktree"], &[])?,
                        _ => return Err(Failure::Unsupported.into()),
                    };
                    let (base, theirs, message, author) = if matches!(request, Request::Pick(_)) {
                        (parent, d.tree, d.message, d.author)
                    } else {
                        let subject = d.message.lines().next().unwrap_or("");
                        (
                            d.tree,
                            parent,
                            format!("Revert \"{subject}\"\n\nThis reverts commit {id}.\n"),
                            String::new(),
                        )
                    };
                    if message.len() > 65536
                        || message.trim().is_empty()
                        || message.contains(['\0', '\u{fffd}'])
                    {
                        return Err(Failure::Message.into());
                    }
                    let next = x.merge(&base, &after, &theirs)?;
                    if next == after {
                        return Err(Failure::Empty.into());
                    }
                    paths.extend(x.changed(&after, &next)?);
                    after = next;
                    steps.push(Step {
                        id: id.clone(),
                        tree: after.clone(),
                        message,
                        author,
                    });
                }
                index = after.clone();
            }
        }
        paths.sort();
        paths.dedup();
        if paths.len() > 512 {
            return Err(Failure::OutputLimit.into());
        }
        if !matches!(
            request,
            Request::Drop(_) | Request::Mixed(_) | Request::Soft(_)
        ) {
            for tree in [&before, &after, &index] {
                let mut seen = HashSet::new();
                for path in x.names(&["ls-tree", "-rz", "--name-only", tree])? {
                    if !seen.insert(path.to_lowercase()) {
                        return Err(Issue::Collision);
                    }
                }
            }
        }
        self.fresh(b)?;
        let mut preview = Preview {
            mapping: vec![],
            stop,
            worktree: b.loc.git_dir.clone(),
            request,
            branch: head.reference.clone(),
            old,
            before,
            after,
            index,
            stash_tip,
            identity,
            steps,
            paths,
            time,
        };
        if let Request::Rebase(plan) = &preview.request
            && preview.stop.is_none()
        {
            let mut parent = plan.onto.clone();
            let mut steps = preview.steps.iter();
            for row in &plan.rows {
                let result = match row.action {
                    Instruction::Drop => None,
                    Instruction::Squash | Instruction::Fixup => Some(parent.clone()),
                    _ => {
                        let step = steps.next().ok_or(Issue::History)?;
                        parent = publish::make_commit(x, &preview, step, &[&parent])?;
                        Some(parent.clone())
                    }
                };
                preview.mapping.push((row.id.clone(), result))
            }
        }
        Ok(preview)
    }
}
