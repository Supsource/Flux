use crate::*;
use gix::{bstr::ByteSlice, sec::Trust};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A worker-safe object store and immutable location. Reopen after configuration changes.
#[derive(Clone)]
pub struct Repository {
    pub(crate) inner: gix::ThreadSafeRepository,
    location: Arc<Location>,
}

pub(crate) fn owned(path: &Path) -> Result<()> {
    if Trust::from_path_ownership(path)? != Trust::Full {
        return Err(Error::Untrusted);
    }
    Ok(())
}

/// Walk ancestors only. A broken Git file is a boundary, not a reason to open a parent.
pub fn discover(path: &Path, cancel: &Cancel) -> Result<PathBuf> {
    cancel.check()?;
    let path = path.canonicalize()?;
    let start = if path.is_file() {
        path.parent().ok_or(Error::Invalid)?
    } else {
        &path
    };
    for candidate in start.ancestors() {
        cancel.check()?;
        let marker = candidate.join(".git");
        match fs::symlink_metadata(&marker) {
            Ok(meta) => {
                if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
                    return Err(Error::Invalid);
                }
                owned(&marker)?;
                return Ok(candidate.to_owned());
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        if candidate.join("HEAD").try_exists()?
            && (candidate.join("objects").try_exists()?
                || candidate.join("commondir").try_exists()?)
        {
            return Ok(candidate.to_owned());
        }
    }
    Err(Error::NotRepository)
}

impl Repository {
    pub fn open(path: impl AsRef<Path>, cancel: &Cancel) -> Result<Self> {
        let root = discover(path.as_ref(), cancel)?;
        owned(&root)?;
        cancel.check()?;
        // No includes, system/user configuration, environment overrides or external drivers.
        let repo = gix::open::Options::isolated()
            .bail_if_untrusted(true)
            // A custom config filter otherwise triggers gix's temporary symlink probe
            // inside the worktree on each status call. Only trust our in-memory override.
            .config_overrides([if cfg!(windows) {
                "core.symlinks=false"
            } else {
                "core.symlinks=true"
            }])
            .filter_config_section(|meta| meta.source == gix::config::Source::Api)
            .strict_config(true)
            .open(&root)
            .map_err(|e| {
                if e.is_permission_denied() {
                    Error::Untrusted
                } else if e.is_unsupported() {
                    Error::Format
                } else {
                    Error::Invalid
                }
            })?;
        cancel.check()?;
        let git_dir = repo.git_dir().canonicalize()?;
        let common_dir = repo.common_dir().canonicalize()?;
        owned(&git_dir)?;
        owned(&common_dir)?;
        let worktree = repo.workdir().map(Path::canonicalize).transpose()?;
        if let Some(w) = &worktree {
            owned(w)?;
            if w != &root && git_dir != root {
                return Err(Error::Invalid);
            }
        }
        let kind = match repo.kind() {
            _ if repo.is_bare() => Kind::Bare,
            gix::repository::Kind::Common => Kind::WorkingTree,
            gix::repository::Kind::LinkedWorkTree => Kind::Linked,
            gix::repository::Kind::Submodule => Kind::Submodule,
        };
        let root = worktree.as_ref().unwrap_or(&git_dir).clone();
        let name = root.file_name().unwrap_or(root.as_os_str()).to_owned();
        let location = Location {
            id: Identity(git_dir.clone()),
            root,
            name,
            git_dir,
            common_dir,
            kind,
            worktree,
        };
        Ok(Self {
            inner: repo.into_sync(),
            location: Arc::new(location),
        })
    }
    pub fn location(&self) -> &Location {
        &self.location
    }
    pub fn metadata(&self, cancel: &Cancel) -> Result<Metadata> {
        cancel.check()?;
        let repo = self.inner.to_thread_local();
        let head = read_head(&repo)?;
        let config = repo.config_snapshot();
        let file = config.plumbing();
        let mut remotes = Vec::new();
        for section in file.sections_by_name("remote").into_iter().flatten() {
            cancel.check()?;
            if let Some(name) = section.header().subsection_name() {
                remotes.push(Remote {
                    name: name.to_vec(),
                });
            }
        }
        remotes.sort_by(|a, b| a.name.cmp(&b.name));
        remotes.dedup();
        let upstream = head.branch().and_then(|b| {
            let name = b.0.as_bstr();
            Some(Upstream {
                remote: Remote {
                    name: file.string_by("branch", Some(name), "remote")?.to_vec(),
                },
                merge_ref: file.string_by("branch", Some(name), "merge")?.to_vec(),
            })
        });
        let mut references = Vec::new();
        for entry in repo.references()?.all()? {
            cancel.check()?;
            let r = entry?;
            let full = r.name().as_bstr().as_bytes();
            let kind = if full.starts_with(b"refs/heads/") {
                RefKind::Local
            } else if full.starts_with(b"refs/remotes/") {
                RefKind::Remote
            } else if full.starts_with(b"refs/tags/") {
                RefKind::Tag
            } else {
                continue;
            };
            if let Some(target) = r.try_id() {
                references.push(Reference {
                    kind,
                    name: full.to_vec(),
                    target: ObjectId(target.to_string()),
                });
            }
        }
        use gix::state::InProgress as State;
        let mut operation = repo.state().map(|v| match v {
            State::Rebase | State::RebaseInteractive => Operation::Rebase,
            State::CherryPick | State::CherryPickSequence => Operation::CherryPick,
            State::Revert | State::RevertSequence => Operation::Revert,
            State::Bisect => Operation::Bisect,
            State::Merge => Operation::Merge,
            State::ApplyMailbox => Operation::ApplyMailbox,
            State::ApplyMailboxRebase => Operation::ApplyOrRebase,
        });
        if operation.is_none() && self.location.git_dir.join("sequencer").try_exists()? {
            operation = Some(Operation::Sequencer);
        }
        Ok(Metadata {
            head,
            remotes,
            references,
            upstream,
            operation,
        })
    }
    pub fn snapshot(&self, generation: u64, options: Options, cancel: &Cancel) -> Result<Snapshot> {
        let metadata = Arc::new(self.metadata(cancel)?);
        self.collect(generation, options, metadata, cancel)
    }
    /// For worktree-only events. Call snapshot for index, ref and operation events.
    pub fn refresh_files(
        &self,
        previous: &Snapshot,
        generation: u64,
        options: Options,
        cancel: &Cancel,
    ) -> Result<Snapshot> {
        if previous.location.id != self.location.id {
            return Err(Error::Changed);
        }
        self.collect(generation, options, previous.metadata.clone(), cancel)
    }
    fn collect(
        &self,
        generation: u64,
        options: Options,
        metadata: Arc<Metadata>,
        cancel: &Cancel,
    ) -> Result<Snapshot> {
        cancel.check()?;
        let index_stamp = mutation::stamp(&self.location)?;
        let status = if self.location.worktree.is_some() {
            Some(self.status(options, cancel)?)
        } else {
            None
        };
        cancel.check()?;
        if metadata.head != read_head(&self.inner.to_thread_local())? {
            return Err(Error::Changed);
        }
        if mutation::stamp(&self.location)? != index_stamp {
            return Err(Error::Changed);
        }
        Ok(Snapshot {
            index_stamp,
            generation,
            location: self.location.clone(),
            metadata,
            status,
        })
    }
}

fn read_head(repo: &gix::Repository) -> Result<Head> {
    let head = repo.head()?;
    let branch = head.referent_name().map(|n| {
        let name = n.as_bstr().as_bytes();
        Branch(name.strip_prefix(b"refs/heads/").unwrap_or(name).to_vec())
    });
    if head.is_unborn() {
        return branch.map(Head::Unborn).ok_or(Error::Invalid);
    }
    let commit = repo.head_commit()?;
    let summary = commit
        .message_raw()?
        .lines()
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .to_vec();
    let commit = Commit {
        id: ObjectId(commit.id.to_string()),
        summary,
    };
    Ok(match branch {
        Some(b) => Head::Attached(b, commit),
        None => Head::Detached(commit),
    })
}
