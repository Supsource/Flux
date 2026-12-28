//! Synchronous, typed write operations. Prepare and execute on background workers.
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod restore;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use restore::Restoration;
mod commit;
pub use commit::{CommitInfo, CommitPlan, Person, Undo, configure};
mod partial;
pub use partial::{Lines, Partial};
mod backend;
mod index;
use crate::{Cancel, Error, Location, Repository, Snapshot};
use backend::Backend;
pub use index::{Direction, Files};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Stale,
    Busy,
    IndexLock,
    RefLock,
    Operation,
    Unsupported,
    Conversion,
    Selection,
    Identity,
    Message,
    Empty,
    Hooks,
    Signing,
    Recovery,
    Permission,
    Full,
    Cancelled,
    Git,
    MissingGit,
    Unknown,
    Partial,
}
impl Failure {
    pub fn message(self) -> &'static str {
        match self {
            Self::Stale => "State changed. Refresh and review the selection again.",
            Self::Busy => "Another Flux operation is using this repository.",
            Self::IndexLock => "Index locked. Wait for the other Git operation, then refresh.",
            Self::RefLock => {
                "Reference update refused. Inspect HEAD and check for other Git operations."
            }
            Self::Operation => "Finish the active Git operation or resolve conflicts outside Flux.",
            Self::Unsupported => {
                "This repository, file type or file size is unsupported for this operation."
            }
            Self::Conversion => {
                "Unsupported content conversion. Use Git with your trusted filters."
            }
            Self::Selection => {
                "Select changed lines in a complete staged or unstaged text diff with whitespace preserved."
            }
            Self::Identity => {
                "Check the repository author and committer names and email addresses."
            }
            Self::Message => "Enter a nonempty single-line subject.",
            Self::Empty => "No eligible changes. Check the index and your selection.",
            Self::Hooks => "Git hooks are configured. Commit with your trusted Git client.",
            Self::Signing => "Signing is required. Use your configured signing client.",
            Self::Recovery => "Recovery unavailable. Check local storage and the current file.",
            Self::Permission => "Permission denied. Check repository ownership and write access.",
            Self::Full => "Storage is full. Free space and inspect repository state.",
            Self::Cancelled => "Cancelled before publication.",
            Self::Git => {
                "Git could not prepare this operation. Refresh and inspect the repository."
            }
            Self::MissingGit => "Install Git 2.39 or newer on PATH.",
            Self::Unknown => {
                "Outcome uncertain. Inspect the refreshed repository before continuing."
            }
            Self::Partial => "Partial operation. Inspect repository state before continuing.",
        }
    }
}
type Result<T> = std::result::Result<T, Failure>;
impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull => Self::Full,
            io::ErrorKind::PermissionDenied => Self::Permission,
            _ => Self::Git,
        }
    }
}
impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        match e {
            Error::Cancelled => Self::Cancelled,
            Error::MissingGit => Self::MissingGit,
            Error::Untrusted | Error::Permission => Self::Permission,
            Error::Unsupported => Self::Unsupported,
            _ => Self::Stale,
        }
    }
}
pub(crate) fn stamp(loc: &Location) -> crate::Result<Option<[u8; 32]>> {
    let path = loc.git_dir.join("index");
    match path.symlink_metadata() {
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other("Expected regular index").into());
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut digest = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n])
    }
    Ok(Some(digest.finalize().into()))
}
static ACTIVE: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);
struct Lease(PathBuf);
impl Lease {
    fn take(loc: &Location) -> Result<Self> {
        let key = loc.common_dir.clone();
        if !ACTIVE
            .lock()
            .map_err(|_| Failure::Busy)?
            .insert(key.clone())
        {
            return Err(Failure::Busy);
        }
        Ok(Self(key))
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut a) = ACTIVE.lock() {
            a.remove(&self.0);
        }
    }
}
struct Lock {
    file: File,
    path: PathBuf,
    owned: bool,
}
impl Lock {
    fn acquire(loc: &Location) -> Result<Self> {
        Self::at(loc.git_dir.join("index.lock"))
    }
    fn at(path: PathBuf) -> Result<Self> {
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(&path).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                Failure::IndexLock
            } else {
                e.into()
            }
        })?;
        Ok(Self {
            file,
            path,
            owned: true,
        })
    }
    fn matches(&self) -> bool {
        let (Ok(a), Ok(b)) = (self.file.metadata(), self.path.symlink_metadata()) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            a.dev() == b.dev() && a.ino() == b.ino()
        }
        #[cfg(not(unix))]
        {
            b.is_file() && a.created().is_ok() && a.created().ok() == b.created().ok()
        }
    }
    fn publish(&mut self, loc: &Location, bytes: &[u8]) -> Result<()> {
        self.file.write_all(bytes)?;
        self.file.sync_all()?;
        if !self.matches() {
            return Err(Failure::IndexLock);
        }
        fs::rename(&self.path, loc.git_dir.join("index"))?;
        self.owned = false;
        if stamp(loc).ok().flatten() != Some(Sha256::digest(bytes).into()) {
            return Err(Failure::Unknown);
        }
        Ok(())
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        if self.owned && self.matches() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn validate(s: &Snapshot, c: &Cancel) -> Result<Repository> {
    c.check()?;
    let l = &s.location;
    if l.worktree.is_none() || s.status.as_ref().and_then(|v| v.files.as_ref()).is_none() {
        return Err(Failure::Unsupported);
    }
    let r = Repository::open(&l.root, c)?;
    if r.location() != l.as_ref() {
        return Err(Failure::Stale);
    }
    let meta = r.metadata(c)?;
    if meta.operation.is_some()
        || s.metadata.operation.is_some()
        || s.status.as_ref().is_some_and(|v| v.summary.conflicts > 0)
    {
        return Err(Failure::Operation);
    }
    if meta.head != s.metadata.head || stamp(l)? != s.index_stamp {
        return Err(Failure::Stale);
    }
    for name in ["index", "HEAD"] {
        let path = l.git_dir.join(name);
        if path.is_symlink() {
            return Err(Failure::Unsupported);
        }
    }
    Ok(r)
}
#[derive(Debug)]
pub struct Receipt {
    pub undo: Option<Undo>,
    pub started: SystemTime,
    pub finished: SystemTime,
    pub identity: crate::Identity,
    pub previous: Option<crate::ObjectId>,
    pub result: Result<Effect>,
    pub cancellation_requested: bool,
}
#[derive(Debug)]
pub enum Effect {
    Undone(crate::ObjectId),
    Index,
    Commit(crate::ObjectId),
    Configured,
    Restored,
    Recovered,
}
fn transact(
    s: &Snapshot,
    c: &Cancel,
    run: impl FnOnce(&Repository, &mut Lock) -> Result<Effect>,
) -> Receipt {
    let started = SystemTime::now();
    let result = (|| {
        let _lease = Lease::take(&s.location)?;
        validate(s, c)?;
        let mut lock = Lock::acquire(&s.location)?;
        let r = validate(s, c)?;
        c.check()?;
        run(&r, &mut lock)
    })();
    Receipt {
        undo: None,
        started,
        finished: SystemTime::now(),
        identity: s.location.id.clone(),
        previous: s.metadata.head.commit().map(|h| h.id.clone()),
        result,
        cancellation_requested: c.check().is_err(),
    }
}

#[cfg(test)]
#[path = "../../tests/support/mod.rs"]
mod support;
#[cfg(test)]
mod safety {
    use super::*;
    #[test]
    fn guards() {
        let f = support::Fixture::new();
        f.write("x", "1");
        f.commit();
        let c = Cancel::default();
        let r = Repository::open(&f.root, &c).unwrap();
        let s = r.snapshot(1, Default::default(), &c).unwrap();
        let attempt = || {
            transact(&s, &c, |_, _| panic!("must not publish"))
                .result
                .unwrap_err()
        };
        let lock = f.root.join(".git/index.lock");
        fs::write(&lock, b"foreign").unwrap();
        assert_eq!(attempt(), Failure::IndexLock);
        assert_eq!(fs::read(&lock).unwrap(), b"foreign");
        fs::remove_file(&lock).unwrap();
        let lease = Lease::take(&s.location).unwrap();
        assert_eq!(attempt(), Failure::Busy);
        drop(lease);
        f.write("x", "2");
        f.git(&["add", "x"]);
        assert_eq!(attempt(), Failure::Stale);
        c.cancel();
        assert_eq!(attempt(), Failure::Cancelled);
        assert!(!lock.exists());
    }
}
