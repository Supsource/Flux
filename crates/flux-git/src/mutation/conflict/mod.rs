//! Worktree-scoped inspection of actual unmerged stages. No revision expressions.
use super::*;
use crate::Operation;
use std::collections::BTreeMap;
mod document;
pub use document::*;
mod publish;
pub use publish::*;

#[derive(Clone, PartialEq, Eq)]
pub struct Stage {
    pub mode: u32,
    pub id: String,
}
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Stages(pub [Option<Stage>; 3]);
impl Stages {
    pub fn kind(&self) -> &'static str {
        if self.0.iter().flatten().any(|s| s.mode == 0o160000) {
            return "Submodule";
        }
        if self.0.iter().flatten().any(|s| s.mode == 0o120000) {
            return "Symbolic link";
        }
        if self
            .0
            .iter()
            .flatten()
            .map(|s| s.mode)
            .collect::<HashSet<_>>()
            .len()
            > 1
        {
            return "Mode change";
        }
        match &self.0 {
            [Some(_), Some(_), Some(_)] => "Both modified",
            [None, Some(_), Some(_)] => "Both added",
            [Some(_), None, Some(_)] => "Deleted in stage 2",
            [Some(_), Some(_), None] => "Deleted in stage 3",
            _ => "Structural conflict",
        }
    }
    fn regular(&self) -> bool {
        matches!(
            self.kind(),
            "Both modified" | "Both added" | "Deleted in stage 2" | "Deleted in stage 3"
        ) && self
            .0
            .iter()
            .flatten()
            .all(|s| matches!(s.mode, 0o100644 | 0o100755))
    }
}
pub fn labels(op: Option<Operation>) -> [&'static str; 3] {
    match op {
        Some(Operation::Rebase) => ["Original parent", "Rebased history", "Replayed change"],
        Some(Operation::Revert) => ["Reverted commit", "Current result", "Reverted parent"],
        Some(Operation::CherryPick) => ["Picked parent", "Current result", "Picked commit"],
        Some(Operation::Merge) => ["Common base", "Current branch", "Incoming branch"],
        _ => ["Base · 1", "Stage 2", "Stage 3"],
    }
}
#[derive(PartialEq, Eq)]
struct State(Vec<Option<[u8; 32]>>);
fn state(s: &Snapshot, c: &Cancel) -> Result<State> {
    let l = &s.location;
    let r = Repository::open(&l.root, c)?;
    if r.location() != l.as_ref() || *s.metadata != r.metadata(c)? || stamp(l)? != s.index_stamp {
        return Err(Failure::Stale);
    }
    let mut parts = vec![fingerprint(&l.common_dir.join("config"))?];
    for name in [
        "HEAD",
        "MERGE_HEAD",
        "MERGE_MSG",
        "MERGE_MODE",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "REBASE_HEAD",
        "ORIG_HEAD",
        "AUTO_MERGE",
        "sequencer/todo",
        "rebase-merge/stopped-sha",
        "rebase-apply/next",
    ] {
        let path = l.git_dir.join(name);
        if path.parent().is_some_and(Path::is_symlink) {
            return Err(Failure::Unsupported);
        }
        parts.push(fingerprint(&path)?)
    }
    Ok(State(parts))
}
fn entries(b: &Backend) -> Result<BTreeMap<PathBuf, Stages>> {
    let mut files = BTreeMap::<PathBuf, Stages>::new();
    for row in b
        .run(&["ls-files", "--unmerged", "-z"], &[])?
        .split(|v| *v == 0)
        .filter(|v| !v.is_empty())
    {
        b.cancel.check()?;
        let tab = row.iter().position(|v| *v == 9).ok_or(Failure::Git)?;
        let path = gix::path::from_bstr(gix::bstr::BStr::new(&row[tab + 1..]))
            .map_err(|_| Failure::Unsupported)?
            .into_owned();
        backend::raw(&path)?;
        let mut fields = std::str::from_utf8(&row[..tab])
            .map_err(|_| Failure::Git)?
            .split(' ');
        let mode =
            u32::from_str_radix(fields.next().ok_or(Failure::Git)?, 8).map_err(|_| Failure::Git)?;
        let id = fields.next().ok_or(Failure::Git)?;
        gix::ObjectId::from_hex(id.as_bytes()).map_err(|_| Failure::Git)?;
        let n = match fields.next() {
            Some("1") => 0,
            Some("2") => 1,
            Some("3") => 2,
            _ => return Err(Failure::Git),
        };
        if fields.next().is_some()
            || files.entry(path).or_default().0[n]
                .replace(Stage {
                    mode,
                    id: id.into(),
                })
                .is_some()
        {
            return Err(Failure::Git);
        }
        if files.len() > 4096 {
            return Err(Failure::OutputLimit);
        }
    }
    Ok(files)
}
pub struct Workspace {
    stash: Option<crate::advanced::Record>,
    snap: Arc<Snapshot>,
    state: State,
    files: BTreeMap<PathBuf, Stages>,
}
impl Workspace {
    pub fn inspect(snap: Arc<Snapshot>, c: &Cancel) -> Result<Self> {
        let key = state(&snap, c)?;
        let b = Backend::new(&snap, c)?;
        b.config()?;
        let files = entries(&b)?;
        if state(&snap, c)? != key {
            return Err(Failure::Stale);
        }
        let mut w = Self {
            snap,
            state: key,
            files,
            stash: None,
        };
        w.stash = w.pending_stash(c)?;
        Ok(w)
    }
    pub fn files(&self) -> &BTreeMap<PathBuf, Stages> {
        &self.files
    }
    pub fn operation(&self) -> Option<Operation> {
        self.snap.metadata.operation
    }
    pub fn open(self: &Arc<Self>, path: &Path, c: &Cancel) -> Result<Document> {
        let stages = self.files.get(path).ok_or(Failure::Selection)?;
        if !stages.regular() {
            return Err(Failure::Unsupported);
        }
        let s = &self.snap;
        if state(s, c)? != self.state {
            return Err(Failure::Stale);
        }
        let repo = Repository::open(&s.location.root, c)?;
        let g = repo.inner.to_thread_local();
        let mut sources = [None, None, None];
        for (target, stage) in sources.iter_mut().zip(&stages.0) {
            c.check()?;
            if let Some(stage) = stage {
                let key = gix::ObjectId::from_hex(stage.id.as_bytes()).map_err(|_| Failure::Git)?;
                if g.find_header(key).map_err(|_| Failure::Git)?.size() > 1024 * 1024 {
                    return Err(Failure::OutputLimit);
                }
                let mut blob = g.find_object(key).map_err(|_| Failure::Git)?;
                if blob.kind != gix::object::Kind::Blob {
                    return Err(Failure::Git);
                }
                *target = Some(std::mem::take(&mut blob.data));
            }
        }
        let disk = index::disk(&s.location, path, c)?;
        if !matches!(disk.mode, 0 | 0o100644 | 0o100755) || disk.bytes.len() > 1024 * 1024 {
            return Err(Failure::Unsupported);
        }
        let editable = sources
            .iter()
            .flatten()
            .chain([&disk.bytes])
            .all(|v| document::supported(v));
        let mut panes: [Source; 3] = Default::default();
        if editable {
            for (source, pane) in sources.iter().zip(panes.iter_mut()) {
                if let Some(data) = source {
                    let text = std::str::from_utf8(data).map_err(|_| Failure::Unsupported)?;
                    pane.spans = crate::diff::syntax::highlight(path, text, c)?;
                    let mut start = 0;
                    for line in text.lines() {
                        pane.lines.push(start..start + line.len());
                        start += line.len() + 1
                    }
                }
            }
        }
        let mut doc = Document {
            editable,
            panes,
            workspace: self.clone(),
            path: path.to_owned(),
            disk,
            sources,
            regions: vec![],
        };
        if doc.editable() {
            doc.regions = document::compare(&doc, c)?
        }
        if state(s, c)? != self.state {
            return Err(Failure::Stale);
        }
        Ok(doc)
    }
}
#[derive(Default)]
pub struct Source {
    pub lines: Vec<std::ops::Range<usize>>,
    pub spans: Vec<crate::diff::syntax::Span>,
}
pub struct Document {
    editable: bool,
    panes: [Source; 3],
    workspace: Arc<Workspace>,
    path: PathBuf,
    disk: index::Disk,
    sources: [Option<Vec<u8>>; 3],
    regions: Vec<Region>,
}
impl Document {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn source(&self, n: usize) -> Option<&[u8]> {
        self.sources.get(n)?.as_deref()
    }
    pub fn working(&self) -> Option<&[u8]> {
        (self.disk.mode != 0).then_some(&self.disk.bytes)
    }
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
    pub fn editable(&self) -> bool {
        self.editable
    }
    pub fn pane(&self, n: usize) -> Option<&Source> {
        self.panes.get(n)
    }
    pub fn same_path(&self, other: &Self) -> bool {
        self.path == other.path && self.workspace.snap.location == other.workspace.snap.location
    }
    pub fn same_input(&self, other: &Self) -> bool {
        self.path == other.path
            && self.disk == other.disk
            && self.workspace.snap.location == other.workspace.snap.location
            && self.workspace.state == other.workspace.state
            && self.workspace.files.get(&self.path) == other.workspace.files.get(&other.path)
    }
}
mod lifecycle;
pub use lifecycle::*;
mod draft;
pub use draft::Draft;
