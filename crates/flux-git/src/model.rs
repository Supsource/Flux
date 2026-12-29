use std::{ffi::OsString, path::PathBuf, sync::Arc};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Identity(pub PathBuf);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    WorkingTree,
    Bare,
    Linked,
    Submodule,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Location {
    pub id: Identity,
    pub name: OsString,
    pub root: PathBuf,
    pub worktree: Option<PathBuf>,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    pub kind: Kind,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch(pub Vec<u8>);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectId(pub String);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: ObjectId,
    pub summary: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    Unborn(Branch),
    Detached(Commit),
    Attached(Branch, Commit),
}
impl Head {
    pub fn branch(&self) -> Option<&Branch> {
        match self {
            Self::Unborn(b) | Self::Attached(b, _) => Some(b),
            Self::Detached(_) => None,
        }
    }
    pub fn commit(&self) -> Option<&Commit> {
        match self {
            Self::Detached(c) | Self::Attached(_, c) => Some(c),
            Self::Unborn(_) => None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub name: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstream {
    pub remote: Remote,
    pub merge_ref: Vec<u8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    Local,
    Remote,
    Tag,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub kind: RefKind,
    pub name: Vec<u8>,
    pub target: ObjectId,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Sequencer,
    Merge,
    Rebase,
    CherryPick,
    Revert,
    Bisect,
    ApplyMailbox,
    ApplyOrRebase,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Metadata {
    pub head: Head,
    pub upstream: Option<Upstream>,
    pub remotes: Vec<Remote>,
    pub references: Vec<Reference>,
    pub operation: Option<Operation>,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Change {
    #[default]
    Clean,
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Untracked,
    Ignored,
    Conflict,
    Type,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Submodule {
    pub new_commit: bool,
    pub tracked: bool,
    pub untracked: bool,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FileStatus {
    pub path: PathBuf,
    pub original: Option<PathBuf>,
    pub index: Change,
    pub worktree: Change,
    pub submodule: Option<Submodule>,
    pub submodule_head: Option<ObjectId>,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub conflicts: usize,
    pub ignored: usize,
}
impl Summary {
    pub fn clean(&self) -> bool {
        self.staged + self.unstaged + self.untracked + self.conflicts == 0
    }
}
#[derive(Debug)]
pub struct Status {
    pub summary: Summary,
    pub files: Option<Vec<FileStatus>>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rewrites {
    Disabled,
    #[default]
    Renames,
    RenamesAndCopies,
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub ignored: bool,
    pub rewrites: Rewrites,
    pub summary_only: bool,
}

#[derive(Debug)]
pub struct Snapshot {
    pub(crate) index_stamp: Option<[u8; 32]>,
    pub generation: u64,
    pub location: Arc<Location>,
    pub metadata: Arc<Metadata>,
    /// Bare repositories have no working-tree status.
    pub status: Option<Status>,
}
