//! Synchronous Git operations. Run from a worker.
pub mod cli;
pub mod credential;
pub mod diff;
mod model;
pub mod mutation;
pub use mutation::branches::{advanced, history};
pub use mutation::{branches, remote, worktrees};
mod process;
pub mod provision;
mod repository;
mod status;
mod watch;
pub use model::*;
pub use repository::{Repository, discover};
pub use watch::{Monitor, Refresh};

use std::{
    fmt, io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>, Arc<std::sync::atomic::AtomicUsize>);
impl Cancel {
    pub fn cancel(&self) {
        self.1.store(1, Ordering::Release);
        self.0.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Acquire) {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
/// Closed error vocabulary. No repository-provided text in diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotRepository,
    Destination,
    Nested,
    Branch,
    Source,
    CloneFailed,
    SshHostChanged,
    SshUnknown,
    SshDenied,
    SshUnavailable,
    SshConfig,
    TransportDenied,
    Busy,
    Invalid,
    Permission,
    Untrusted,
    Format,
    Corrupt,
    MissingGit,
    Unsupported,
    Command(Option<i32>),
    Io(io::ErrorKind),
    Cancelled,
    Timeout,
    OutputLimit,
    Internal,
    Changed,
    Watcher,
}
impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::Destination => "Choose a writable parent and an unused folder or file name.",
            Self::Nested => {
                "Choose a location outside Git or explicitly allow nested initialization."
            }
            Self::Branch => "Choose a valid Git branch name.",
            Self::Source => {
                "Use HTTPS, SSH, user@host:path or a local repository. Omit credentials."
            }
            Self::SshHostChanged => {
                "SSH host key changed. Stop and verify the server fingerprint independently."
            }
            Self::SshUnknown => {
                "Host key verification failed. Verify the host and known_hosts outside Flux."
            }
            Self::SshDenied => {
                "SSH authentication rejected. Check SSH_AUTH_SOCK, loaded keys, default identities and repository access."
            }
            Self::SshUnavailable => "OpenSSH unavailable. Install ssh and check PATH.",
            Self::SshConfig => {
                "SSH host or configuration unsupported. Use a full hostname. Flux ignores SSH aliases and config."
            }
            Self::TransportDenied => {
                "HTTPS access denied. Check GitHub App access or reconnect via Browse GitHub. External helpers are disabled."
            }
            Self::CloneFailed => {
                "Clone failed. Check access, branch, network and SSH agent or host trust."
            }
            Self::Busy => "Another repository operation is running.",
            Self::NotRepository => "This folder is not inside a Git repository.",
            Self::Invalid => "Git metadata is missing or invalid.",
            Self::Permission => "Permission denied. Check access to the repository.",
            Self::Untrusted => "Repository ownership could not be verified.",
            Self::Format => "This repository format is not supported.",
            Self::Corrupt => "Git metadata could not be read. Check the repository for corruption.",
            Self::MissingGit => "No Git executable found on PATH.",
            Self::Unsupported => "This operation is not supported.",
            Self::Command(_) => "Git exited unsuccessfully.",
            Self::Io(io::ErrorKind::NotFound) => "The selected path no longer exists.",
            Self::Io(_) => "A filesystem operation failed.",
            Self::Cancelled => "Operation cancelled.",
            Self::OutputLimit => "Git output exceeded its safety limit. Reduce the operation size.",
            Self::Timeout => "Git timed out.",
            Self::Internal => "Inspection failed unexpectedly.",
            Self::Changed => "Repository changed during inspection. Refresh to try again.",
            Self::Watcher => "Automatic refresh unavailable. Refresh manually.",
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::PermissionDenied => Self::Permission,
            k => Self::Io(k),
        }
    }
}
impl From<gix::Error> for Error {
    fn from(e: gix::Error) -> Self {
        if e.is_cancelled() {
            Self::Cancelled
        } else if e.is_permission_denied() {
            Self::Permission
        } else if e.is_unsupported() {
            Self::Format
        } else if e.is_validation() {
            Self::Invalid
        } else {
            Self::Corrupt
        }
    }
}
pub use mutation::conflict;
