//! Explicit remote operations. All entry points are synchronous worker calls.
use super::{Backend, Failure, Lease, Lock, validate};
use crate::{
    Cancel, Error, Head, Snapshot,
    credential::Credential,
    process::{self, Policy, Running},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
};
mod config;
pub(super) mod pull;
mod transport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Local(Failure),
    UnsafeConfig,
    InvalidName,
    Destination,
    Missing,
    History,
    Dirty,
    Diverged,
    Rejected,
    Uncertain,
    Hooks,
    Transport(Error),
    AfterFetch,
    Published,
    RefConflict,
    Integration,
}
impl Issue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Local(e) => e.message(),
            Self::UnsafeConfig => {
                "Unsupported remote settings. Check rewrites, multiple URLs, includes, mirror mode and refspecs."
            }
            Self::InvalidName => {
                "Use a simple remote name and a valid branch name. Check for duplicates."
            }
            Self::Destination => {
                "Use credential-free HTTPS, SSH or a trusted local bare repository."
            }
            Self::Missing => {
                "Select a configured remote and branch. Fetch missing tracking refs first."
            }
            Self::History => {
                "Incomplete or unsupported history. Check shallow state, missing objects and upstream."
            }
            Self::Dirty => {
                "Pull requires clean tracked files, index and no untracked or ignored files. Review changes first."
            }
            Self::Diverged => {
                "Fetch succeeded. Both sides have unique commits. Resolve divergence outside Flux."
            }
            Self::Rejected => {
                "Push rejected. Fetch and review the target, lease and server permissions."
            }
            Self::Uncertain => {
                "Push outcome unknown. Verify the push destination before attempting another update."
            }
            Self::Hooks => {
                "Required hook, signing or filter configuration is unsupported. Use trusted Git externally."
            }
            Self::Transport(e) => match e {
                Error::Command(_) => {
                    "Transfer failed. Check connection, repository access and credentials."
                }
                _ => e.message(),
            },
            Self::AfterFetch => {
                "Fetch succeeded. Integration stopped. Check cleanliness, ancestry, hooks and current HEAD."
            }
            Self::Published => {
                "Push succeeded but local tracking failed. Fetch or configure upstream separately."
            }
            Self::RefConflict => {
                "Reference publication failed or is uncertain. Refresh and inspect tracking refs."
            }
            Self::Integration => {
                "Fetch succeeded. Integration outcome uncertain. Inspect HEAD, index and files before retrying."
            }
        }
    }
}
impl From<Failure> for Issue {
    fn from(e: Failure) -> Self {
        Self::Local(e)
    }
}
impl From<Error> for Issue {
    fn from(e: Error) -> Self {
        Self::Local(e.into())
    }
}
impl From<std::io::Error> for Issue {
    fn from(e: std::io::Error) -> Self {
        Self::Local(e.into())
    }
}
pub type Result<T> = std::result::Result<T, Issue>;

#[derive(Clone, PartialEq, Eq)]
pub struct Remote {
    pub name: String,
    pub fetch: Vec<String>,
    pub push: Vec<String>,
    pub refspecs: Vec<String>,
    pub supported: bool,
}
impl Remote {
    pub fn destination(&self, write: bool) -> Result<&str> {
        if !self.supported {
            return Err(Issue::UnsafeConfig);
        }
        let list = if write && !self.push.is_empty() {
            &self.push
        } else {
            &self.fetch
        };
        if list.len() != 1 {
            return Err(Issue::UnsafeConfig);
        }
        config::protocol(&list[0])?;
        Ok(&list[0])
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divergence {
    Detached,
    Unborn,
    Untracked,
    Missing,
    Unknown,
    Counts { ahead: u64, behind: u64 },
}
impl Divergence {
    pub fn label(self) -> String {
        match self {
            Self::Detached => "Detached HEAD".into(),
            Self::Unborn => "Unborn".into(),
            Self::Untracked => "No upstream".into(),
            Self::Missing => "Tracking ref missing".into(),
            Self::Unknown => "Unknown history".into(),
            Self::Counts {
                ahead: 0,
                behind: 0,
            } => "Up to date".into(),
            Self::Counts { ahead, behind } => format!(
                "↑ {ahead}  ↓ {behind}{}",
                if ahead > 0 && behind > 0 {
                    "  Diverged"
                } else {
                    ""
                }
            ),
        }
    }
}
pub struct State {
    snapshot: Arc<Snapshot>,
    stamp: [u8; 32],
    pub remotes: Vec<Remote>,
    pub upstream: Option<(String, String)>,
    pub divergence: Divergence,
    pub branch: Option<String>,
    pub tip: Option<String>,
    refs: BTreeMap<String, String>,
    pub restricted: bool,
    pub incomplete: bool,
    pub push_default: Option<String>,
}
pub enum Edit {
    Add {
        name: String,
        url: String,
    },
    Urls {
        name: String,
        url: String,
        push: Option<String>,
    },
    Rename {
        from: String,
        to: String,
    },
    Remove(String),
    Track {
        remote: String,
        branch: String,
    },
}
#[derive(Clone, PartialEq, Eq)]
pub enum Operation {
    Verify {
        push: bool,
    },
    Fetch {
        prune: bool,
        tags: bool,
    },
    Pull,
    Push,
    /// Single same-name local head, with an exact remote expectation (None means absent).
    Member {
        tip: String,
        expected: Option<String>,
        rewrite: bool,
    },
    Publish {
        track: bool,
    },
    Lease {
        expected: String,
    },
}
impl Operation {
    pub fn writes_remote(&self) -> bool {
        matches!(
            self,
            Self::Push | Self::Member { .. } | Self::Publish { .. } | Self::Lease { .. }
        )
    }
    pub fn push_url(&self) -> bool {
        self.writes_remote() || matches!(self, Self::Verify { push: true })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Checking,
    Authenticating,
    Connecting,
    Receiving,
    Sending,
    Updating,
    Integrating,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub new: usize,
    pub updated: usize,
    pub forced: usize,
    pub pruned: usize,
    pub tags: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Verified(Option<String>),
    Fetched(Changes),
    FastForward,
    Current,
    Pushed,
    Published,
}

fn text(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| Issue::UnsafeConfig)
}
fn check_name(name: &str, branch: bool) -> Result<()> {
    if name.is_empty()
        || name.len() > 240
        || name.starts_with('-')
        || name == "HEAD"
        || name.contains("..")
        || name
            .split('/')
            .any(|p| p.is_empty() || p.starts_with('.') || p.ends_with('.') || p.ends_with(".lock"))
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b) || (branch && b == b'/'))
    {
        return Err(Issue::InvalidName);
    }
    Ok(())
}
pub(super) fn counts(b: &Backend, local: &str, other: &str) -> Result<Divergence> {
    if b.loc.common_dir.join("shallow").try_exists()?
        || b.loc.common_dir.join("info/grafts").try_exists()?
    {
        return Ok(Divergence::Unknown);
    }
    let raw = b.run(
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{local}...{other}"),
            "--",
        ],
        &[],
    )?;
    let mut nums = text(&raw)?.split_whitespace().map(str::parse::<u64>);
    match (nums.next(), nums.next()) {
        (Some(Ok(ahead)), Some(Ok(behind))) => Ok(Divergence::Counts { ahead, behind }),
        _ => Err(Issue::History),
    }
}
impl State {
    /// Validate before a desktop job records any user-entered target.
    pub fn publication_destination(&self, name: &str, branch: &str) -> Result<&str> {
        check_name(branch, true)?;
        self.remote(name)?.destination(true)
    }
    pub fn common(&self) -> &Path {
        &self.snapshot.location.common_dir
    }
    pub fn root(&self) -> &Path {
        &self.snapshot.location.root
    }
    /// Recheck the reviewed configuration before any account lookup. Execution
    /// repeats this under the shared repository lease before starting Git.
    pub fn credential_destination(&self, name: &str, op: &Operation, c: &Cancel) -> Result<&str> {
        let b = Backend::inspect(&self.snapshot, c)?;
        self.current(&b)?;
        let url = self.remote(name)?.destination(op.push_url())?;
        crate::credential::github_path(url).ok_or(Issue::Destination)?;
        Ok(url)
    }
    pub fn remote(&self, name: &str) -> Result<&Remote> {
        self.remotes
            .iter()
            .find(|r| r.name == name)
            .ok_or(Issue::Missing)
    }
    pub fn tracking(&self, name: &str, branch: &str) -> Option<&str> {
        self.refs
            .get(&format!("refs/remotes/{name}/{branch}"))
            .map(String::as_str)
    }
    pub fn inspect(s: Arc<Snapshot>, c: &Cancel) -> Result<Self> {
        Self::inspect_cached(s, c, None)
    }
    pub fn inspect_cached(s: Arc<Snapshot>, c: &Cancel, previous: Option<&State>) -> Result<Self> {
        let b = Backend::inspect(&s, c)?;
        let (stamp, remotes, restricted, push_default) = config::read(&b, &s)?;
        let branch = s
            .metadata
            .head
            .branch()
            .and_then(|v| text(&v.0).ok())
            .map(String::from);
        let tip = s.metadata.head.commit().map(|v| v.id.0.clone());
        let upstream: Option<(String, String)> = s.metadata.upstream.as_ref().and_then(|u| {
            Some((
                text(&u.remote.name).ok()?.into(),
                text(&u.merge_ref).ok()?.strip_prefix("refs/heads/")?.into(),
            ))
        });
        if let Some((name, target)) = &upstream {
            check_name(name, false)?;
            check_name(target, true)?;
        }
        let refs: BTreeMap<_, _> = s
            .metadata
            .references
            .iter()
            .filter_map(|r| Some((text(&r.name).ok()?.to_owned(), r.target.0.clone())))
            .collect();
        let incomplete = s.location.common_dir.join("shallow").try_exists()?
            || s.location.common_dir.join("info/grafts").try_exists()?;
        let divergence = match (&s.metadata.head, &upstream) {
            (Head::Detached(_), _) => Divergence::Detached,
            (Head::Unborn(_), _) => Divergence::Unborn,
            (_, None) if s.metadata.upstream.is_some() => Divergence::Unknown,
            (_, None) => Divergence::Untracked,
            (Head::Attached(_, h), Some((name, target))) => {
                if incomplete
                    || !remotes.iter().any(|r| r.name == *name && r.supported)
                    || restricted
                {
                    Divergence::Unknown
                } else if let Some(other) = refs.get(&format!("refs/remotes/{name}/{target}")) {
                    if let Some(prev) = previous.filter(|p| {
                        p.snapshot.location == s.location
                            && p.tip == tip
                            && p.upstream == upstream
                            && p.tracking(name, target) == Some(other)
                            && matches!(p.divergence, Divergence::Counts { .. })
                            && !s.location.common_dir.join("shallow").exists()
                    }) {
                        prev.divergence
                    } else {
                        counts(&b, &h.id.0, other).unwrap_or(Divergence::Unknown)
                    }
                } else {
                    Divergence::Missing
                }
            }
        };
        c.check()?;
        Ok(Self {
            snapshot: s,
            stamp,
            remotes,
            branch,
            tip,
            upstream,
            refs,
            divergence,
            restricted,
            incomplete,
            push_default,
        })
    }
    fn current(&self, b: &Backend) -> Result<()> {
        let repo = validate(&self.snapshot, &b.cancel)?;
        let (stamp, remotes, blocked, _) = config::read(b, &self.snapshot)?;
        if blocked || self.restricted {
            return Err(Issue::UnsafeConfig);
        }
        let meta = repo.metadata(&b.cancel)?;
        if self.tip.as_deref() != meta.head.commit().map(|v| v.id.0.as_str())
            || self.branch.as_deref() != meta.head.branch().and_then(|v| text(&v.0).ok())
            || meta.upstream != self.snapshot.metadata.upstream
            || meta.remotes != self.snapshot.metadata.remotes
            || stamp != self.stamp
            || remotes != self.remotes
            || meta.references != self.snapshot.metadata.references
        {
            return Err(Failure::Stale.into());
        }
        Ok(())
    }
}
