//! Local branch snapshots. Accept only identities from this catalog or full commit IDs.
use super::{Backend, Failure, Lease, remote, validate};
use crate::{
    Cancel, Snapshot,
    process::{self, Policy, Running},
};
use std::{collections::HashSet, sync::Arc};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Local(Failure),
    Name,
    Collision,
    Missing,
    Occupied,
    Dirty,
    Unmerged,
    History,
    Partial,
    PopIncomplete,
    RecoveryFull,
    StashStack,
    Uncertain,
    Conflict,
    Nonlinear,
}
impl Issue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Local(f) => f.message(),
            Self::Name => "Use a valid branch name without revision syntax or reserved prefixes.",
            Self::Collision => "Name already used, including case or directory collisions.",
            Self::Missing => "Reference or commit unavailable. Refresh and check the source.",
            Self::Occupied => "Branch checked out in a worktree. Switch there first.",
            Self::Dirty => {
                "Review staged, working, untracked and ignored files. A clean checkout is required."
            }
            Self::Unmerged => {
                "Tip is not contained in the current local branch. Compare before deleting."
            }
            Self::History => "Incomplete history or no unique merge base. Try direct comparison.",
            Self::Partial => {
                "Branch created. Tracking or checkout did not finish. Inspect refs before retrying."
            }
            Self::Uncertain => {
                "Operation incomplete or outcome unknown. Inspect HEAD, refs, index and files before retrying."
            }
            Self::RecoveryFull => {
                "Recovery is full. Review and release a completed point before continuing."
            }
            Self::StashStack => "Pop and drop require a single stash. Apply keeps all entries.",
            Self::PopIncomplete => {
                "Applied. Stash removal unverified. Inspect before any further action."
            }
            Self::Nonlinear => {
                "Select up to 16 linear commits ending at HEAD. Exclude roots and merge commits."
            }
            Self::Conflict => {
                "Operation cannot proceed safely. Review conflicts or unsupported state."
            }
        }
    }
}
impl From<Failure> for Issue {
    fn from(f: Failure) -> Self {
        Self::Local(f)
    }
}
impl From<crate::Error> for Issue {
    fn from(e: crate::Error) -> Self {
        Self::Local(e.into())
    }
}
impl From<std::io::Error> for Issue {
    fn from(e: std::io::Error) -> Self {
        Self::Local(e.into())
    }
}
type Result<T> = std::result::Result<T, Issue>;
fn text(b: &[u8]) -> Result<&str> {
    std::str::from_utf8(b).map_err(|_| Failure::Unsupported.into())
}
fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub reference: String,
    pub tip: String,
    pub upstream: String,
    pub occupied: bool,
    pub current: bool,
    pub default_hint: bool,
    pub subject: String,
    pub author: String,
    pub date: String,
    search: String,
}
impl Entry {
    pub fn local(&self) -> bool {
        self.reference.starts_with("refs/heads/")
    }
    pub fn remote(&self) -> bool {
        self.reference.starts_with("refs/remotes/")
    }
    pub fn name(&self) -> &str {
        self.reference
            .splitn(3, '/')
            .nth(2)
            .unwrap_or(&self.reference)
    }
}
pub struct Catalog {
    snap: Arc<Snapshot>,
    entries: Vec<Entry>,
    local_names: std::collections::BTreeSet<String>,
    config: Option<[u8; 32]>,
    relationship: std::sync::Mutex<Option<Relationship>>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Local,
    Remote,
    Tracking,
    Untracked,
    Occupied,
    Tags,
}
impl Catalog {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub fn get(&self, r: &str) -> Option<&Entry> {
        self.entries
            .binary_search_by(|e| e.reference.as_str().cmp(r))
            .ok()
            .map(|i| &self.entries[i])
    }
    pub fn head(&self) -> Option<&Entry> {
        self.entries.iter().find(|e| e.current)
    }
    pub fn inspect(snap: Arc<Snapshot>, c: &Cancel) -> Result<Self> {
        let repo = crate::Repository::open(&snap.location.root, c)?;
        if repo.location() != snap.location.as_ref() || repo.metadata(c)? != *snap.metadata {
            return Err(Failure::Stale.into());
        }
        let b = Backend::inspect(&snap, c)?;
        b.config()?;
        let config = super::fingerprint(&b.loc.common_dir.join("config"))?;
        let mut entries = vec![];
        let mut hints = HashSet::new();
        let format = concat!(
            "--format=%(refname)%00%(objectname)%00%(objecttype)%00",
            "%(*objectname)%00%(*objecttype)%00%(upstream)%00%(symref)%00",
            "%(authorname)%00%(authordate:short)%00%(subject)%00"
        );
        // Large catalogs defer commit decoration. Tags still require object peeling.
        let raw = if snap.metadata.references.len() > 512 {
            let compact = concat!(
                "--format=%(refname)%00%(objectname)%00%(objecttype)%00%00%00",
                "%(upstream)%00%(symref)%00%00%00%00"
            );
            let mut refs = b.run(
                &[
                    "for-each-ref",
                    "--sort=refname",
                    compact,
                    "refs/heads/",
                    "refs/remotes/",
                ],
                &[],
            )?;
            refs.extend(b.run(
                &["for-each-ref", "--sort=refname", format, "refs/tags/"],
                &[],
            )?);
            refs
        } else {
            b.run(
                &[
                    "for-each-ref",
                    "--sort=refname",
                    format,
                    "refs/heads/",
                    "refs/remotes/",
                    "refs/tags/",
                ],
                &[],
            )?
        };
        let checked = occupied(&b)?;
        let current = snap
            .metadata
            .head
            .branch()
            .map(|n| format!("refs/heads/{}", String::from_utf8_lossy(&n.0)));
        for line in raw.split(|v| *v == 10).filter(|l| !l.is_empty()) {
            c.check()?;
            let mut fields = line.split(|v| *v == 0);
            let mut next = || fields.next().ok_or(Issue::Missing);
            let reference = text(next()?)?.to_owned();
            let direct = text(next()?)?;
            let kind = next()?;
            let peeled = text(next()?)?;
            let pk = next()?;
            let upstream = text(next()?)?.to_owned();
            let sym = text(next()?)?;
            if !sym.is_empty() {
                if reference.starts_with("refs/remotes/") && reference.ends_with("/HEAD") {
                    hints.insert(sym.to_owned());
                }
                continue;
            }
            let tip = if kind == b"commit" {
                direct
            } else if pk == b"commit" {
                peeled
            } else {
                continue;
            };
            if !oid(tip) {
                return Err(Failure::Unsupported.into());
            }
            let author = String::from_utf8_lossy(next()?).into_owned();
            let date = text(next()?)?.to_owned();
            let subject = String::from_utf8_lossy(next()?)
                .chars()
                .take(240)
                .collect::<String>();
            let is_head = current.as_ref() == Some(&reference);
            let search = format!("{reference} {upstream} {subject}").to_lowercase();
            entries.push(Entry {
                current: is_head,
                occupied: checked.contains(&reference) && !is_head,
                reference,
                tip: tip.into(),
                upstream,
                default_hint: false,
                author,
                date,
                subject,
                search,
            });
        }
        for e in &mut entries {
            e.default_hint = hints.contains(&e.reference)
        }
        if let crate::Head::Detached(h) = &snap.metadata.head {
            entries.insert(
                0,
                Entry {
                    reference: "HEAD".into(),
                    tip: h.id.0.clone(),
                    current: true,
                    occupied: false,
                    upstream: String::new(),
                    subject: String::from_utf8_lossy(&h.summary).into_owned(),
                    author: String::new(),
                    date: String::new(),
                    search: "detached head".into(),
                    default_hint: false,
                },
            );
        }
        if entries.iter().find(|e| e.current).map(|e| &e.tip)
            != snap.metadata.head.commit().map(|h| &h.id.0)
        {
            return Err(Failure::Stale.into());
        }
        Ok(Self {
            snap,
            local_names: entries
                .iter()
                .filter(|e| e.local())
                .map(|e| e.name().to_lowercase())
                .collect(),
            entries,
            config,
            relationship: Default::default(),
        })
    }
    pub fn search(&self, q: &str, filter: Filter) -> Vec<usize> {
        let q = q.trim().to_lowercase();
        let mut matches = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if !match filter {
                Filter::All => true,
                Filter::Local => e.local(),
                Filter::Remote => e.remote(),
                Filter::Tracking => !e.upstream.is_empty(),
                Filter::Untracked => e.local() && e.upstream.is_empty(),
                Filter::Occupied => e.occupied,
                Filter::Tags => e.reference.starts_with("refs/tags/"),
            } {
                continue;
            }
            let score = if q.is_empty() {
                0
            } else if let Some(pos) = e.search.find(&q) {
                pos + 1
            } else {
                // Keep subsequences inside the branch name. A namespace prefix
                // and a later commit subject must never combine into a match.
                let path = e.search.split(' ').next().unwrap_or_default();
                let mut chars = path.splitn(3, '/').nth(2).unwrap_or(path).chars();
                if !q.chars().all(|ch| chars.any(|c| c == ch)) {
                    continue;
                }
                usize::MAX
            };
            matches.push((score, i))
        }
        matches.sort_unstable();
        matches.into_iter().map(|(_, i)| i).collect()
    }
    pub fn valid_name(&self, n: &str) -> Result<()> {
        if n.is_empty()
            || n.len() > 240
            || n.starts_with(['-', '/'])
            || n.starts_with("refs/")
            || n == "@"
            || n.eq_ignore_ascii_case("HEAD")
            || oid(n)
            || n.contains("..")
            || n.contains("@{")
            || n.chars()
                .any(|ch| ch.is_control() || " ~^:?*[\\".contains(ch))
            || n.split('/').any(|v| {
                v.is_empty() || v.starts_with('.') || v.ends_with('.') || v.ends_with(".lock")
            })
        {
            return Err(Issue::Name);
        }
        let key = n.to_lowercase();
        let prefix = format!("{key}/");
        if self.local_names.contains(&key)
            || key
                .match_indices('/')
                .any(|(i, _)| self.local_names.contains(&key[..i]))
            || self
                .local_names
                .range(prefix.clone()..)
                .next()
                .is_some_and(|v| v.starts_with(&prefix))
        {
            return Err(Issue::Collision);
        }
        Ok(())
    }
    pub fn matches(&self, s: &Snapshot) -> bool {
        self.snap.location == s.location
            && self.snap.metadata == s.metadata
            && self.snap.index_stamp == s.index_stamp
            && self.snap.status.as_ref().map(|s| s.summary) == s.status.as_ref().map(|s| s.summary)
    }
    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snap
    }
}
fn occupied(b: &Backend) -> Result<HashSet<String>> {
    let raw = b.run(&["worktree", "list", "--porcelain", "-z"], &[])?;
    raw.split(|v| *v == 0)
        .filter_map(|v| v.strip_prefix(b"branch "))
        .map(|v| text(v).map(str::to_owned))
        .collect()
}
mod edit;
pub use edit::Edit;
impl From<remote::Issue> for Issue {
    fn from(e: remote::Issue) -> Self {
        match e {
            remote::Issue::Dirty => Self::Dirty,
            remote::Issue::Local(e) => Self::Local(e),
            remote::Issue::Hooks => Self::Local(Failure::Hooks),
            remote::Issue::Integration => Self::Uncertain,
            _ => Self::History,
        }
    }
}
impl Catalog {
    pub(in crate::mutation) fn fresh(&self, b: &Backend) -> Result<()> {
        if self.entries.iter().any(|e| e.tip.len() != 40) {
            return Err(Failure::Unsupported.into());
        }
        let repo = validate(&self.snap, &b.cancel)?;
        if repo.metadata(&b.cancel)?.references != self.snap.metadata.references
            || super::fingerprint(&b.loc.common_dir.join("config"))? != self.config
        {
            return Err(Failure::Stale.into());
        }
        if b.loc.common_dir.join("config.lock").try_exists()? {
            return Err(Failure::Busy.into());
        }
        if b.loc.git_dir.join("index.lock").try_exists()? {
            return Err(Failure::IndexLock.into());
        }
        let worktrees = b.loc.common_dir.join("worktrees");
        if worktrees.try_exists()? {
            for wt in std::fs::read_dir(worktrees)? {
                let dir = wt?.path();
                for state in ["rebase-merge", "rebase-apply", "BISECT_START", "sequencer"] {
                    if dir.join(state).try_exists()? {
                        return Err(Failure::Operation.into());
                    }
                }
            }
        }
        let cfg = b.config()?;
        b.check_index_hooks(&cfg)?;
        if cfg.keys().any(|k| {
            k.starts_with("include")
                || k.starts_with("rebase.") && k.ends_with("autostash")
                || matches!(
                    k.as_str(),
                    "core.worktree" | "core.alternaterefscommand" | "extensions.worktreeconfig"
                )
        }) {
            return Err(Failure::Unsupported.into());
        }
        for hook in [
            "reference-transaction",
            "post-checkout",
            "pre-merge-commit",
            "post-merge",
        ] {
            if b.loc.common_dir.join("hooks").join(hook).try_exists()? {
                return Err(Failure::Hooks.into());
            }
        }
        Ok(())
    }
    fn resolve(&self, b: &Backend, r: &str) -> Result<String> {
        let expected = if oid(r) {
            r
        } else {
            &self.get(r).ok_or(Issue::Missing)?.tip
        };
        let out = b
            .run(
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{r}^{{commit}}"),
                ],
                &[],
            )
            .map_err(|_| Issue::Missing)?;
        if text(&out)?.trim() != expected {
            return Err(Failure::Stale.into());
        }
        Ok(expected.into())
    }
}
mod compare;
pub use compare::{Comparison, Delta, FileComparison, Relationship, Summary};
mod merge;
pub use merge::{Plan, Strategy};

pub mod advanced;
pub mod history;
