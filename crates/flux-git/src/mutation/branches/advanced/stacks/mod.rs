//! Explicit profile-local chains. Observed ancestry never changes a declaration.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};
mod replay;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: u64,
    pub reference: String,
    pub boundary: String,
    pub tip: String,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    pub id: u64,
    pub name: String,
    pub base: String,
    pub recorded: String,
    pub nodes: Vec<Node>,
}
impl Stack {
    pub fn parent(&self, index: usize) -> Option<&str> {
        self.nodes.get(index)?;
        Some(if index == 0 {
            &self.base
        } else {
            &self.nodes[index - 1].reference
        })
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub reference: String,
    pub old: String,
    pub new: String,
    pub backup: String,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub id: u64,
    pub time: u64,
    pub before: Vec<Stack>,
    pub after: Vec<Stack>,
    pub changes: Vec<Change>,
    pub expected: BTreeMap<String, String>,
    pub published: bool,
    pub checkout: PathBuf,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    version: u32,
    common: PathBuf,
    revision: u64,
    stacks: Vec<Stack>,
    pending: Option<Record>,
    history: Vec<Record>,
    checkpoint: Option<Draft>,
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}
fn full(id: &str) -> bool {
    id.len() == 40 && oid(id)
}
fn name_ok(n: &str) -> bool {
    !n.trim().is_empty() && n.len() <= 120 && !n.chars().any(char::is_control)
}
fn local(n: &str) -> bool {
    n.strip_prefix("refs/heads/").is_some_and(|s| {
        name_ok(s)
            && !s.contains([' ', '~', '^', ':', '?', '*', '[', '\\'])
            && !s.contains("..")
            && !s.contains("@{")
            && !s.starts_with('-')
    })
}
fn validate_stacks(stacks: &[Stack]) -> Result<()> {
    if stacks.len() > 64 {
        return Err(Failure::OutputLimit.into());
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut members = HashSet::new();
    for s in stacks {
        if !local(&s.base)
            || !full(&s.recorded)
            || !name_ok(&s.name)
            || !ids.insert(s.id)
            || !names.insert(s.name.to_lowercase())
            || s.nodes.len() > 16
        {
            return Err(Issue::Name);
        }
        for n in &s.nodes {
            if !local(&n.reference)
                || !full(&n.tip)
                || !full(&n.boundary)
                || !ids.insert(n.id)
                || !members.insert(n.reference.to_lowercase())
            {
                return Err(Issue::Collision);
            }
        }
    }
    if stacks
        .iter()
        .any(|s| members.contains(&s.base.to_lowercase()))
    {
        return Err(Issue::Collision);
    }
    Ok(())
}
impl Book {
    fn load(file: &Path, common: &Path) -> Result<Self> {
        match file.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    version: 1,
                    common: common.into(),
                    revision: 0,
                    stacks: vec![],
                    pending: None,
                    history: vec![],
                    checkpoint: None,
                });
            }
            Ok(m) if m.is_file() && m.len() <= 8388608 => (),
            _ => return Err(Failure::Recovery.into()),
        }
        let book: Self = serde_json::from_slice(&fs::read(file)?).map_err(|_| Failure::Recovery)?;
        if book.version != 1
            || book.common != common
            || book.history.len() > 32
            || book.revision > u64::MAX - 100
        {
            return Err(Failure::Recovery.into());
        }
        validate_stacks(&book.stacks)?;
        for r in book.history.iter().chain(book.pending.iter()) {
            validate_stacks(&r.before)?;
            validate_stacks(&r.after)?;
            if r.id > book.revision
                || r.expected.len() > 18
                || r.expected
                    .iter()
                    .any(|(name, id)| !local(name) || !full(id))
                || r.changes.is_empty()
                || r.changes.len() > 16
                || r.changes.iter().enumerate().any(|(i, x)| {
                    !local(&x.reference)
                        || r.expected.get(&x.reference) != Some(&x.old)
                        || !full(&x.old)
                        || !full(&x.new)
                        || x.old == x.new
                        || !r
                            .after
                            .iter()
                            .flat_map(|s| &s.nodes)
                            .any(|n| n.reference == x.reference && n.tip == x.new)
                        || x.backup != backup(r.id, i)
                })
            {
                return Err(Failure::Recovery.into());
            }
        }
        Ok(book)
    }
    fn save(&self, file: &Path, next: &Self) -> Result<()> {
        let parent = file.parent().ok_or(Failure::Recovery)?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec(next).map_err(|_| Failure::Recovery)?;
        if bytes.len() > 8388608 {
            return Err(Issue::RecoveryFull);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        if Self::load(file, &self.common)? != *self {
            return Err(Failure::Stale.into());
        }
        tmp.persist(file).map_err(|_| Failure::Recovery)?;
        #[cfg(unix)]
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    }
}
fn backup(id: u64, index: usize) -> String {
    format!("refs/flux/stacks/{id}/{index}")
}
pub struct Workspace {
    catalog: Arc<Catalog>,
    file: PathBuf,
    book: Book,
}
#[derive(Clone)]
pub enum Edit {
    Create {
        name: String,
        base: String,
    },
    Rename(String),
    Adopt {
        branch: String,
        index: usize,
    },
    Remove(usize),
    /// Retain the leaf identity and original boundary. Replay is a separate action.
    MoveLeaf(u64),
    /// Detach a suffix under the original external base.
    Split {
        index: usize,
        name: String,
    },
    Forget,
}
pub struct Proposal {
    catalog: Arc<Catalog>,
    before: Book,
    after: Book,
}
impl Proposal {
    pub fn stacks(&self) -> &[Stack] {
        &self.after.stacks
    }
}
pub struct Health {
    pub reference: String,
    pub parent: String,
    pub state: &'static str,
    pub count: Option<u64>,
    pub occupied: bool,
    pub published: bool,
}
impl Workspace {
    pub fn open(snapshot: Arc<Snapshot>, dir: &Path, c: &Cancel) -> Result<Self> {
        let common = &snapshot.location.common_dir;
        let file = dir.join(format!(
            "{}.json",
            hash(common.as_os_str().as_encoded_bytes())
        ));
        let book = Book::load(&file, common)?;
        Ok(Self {
            catalog: Arc::new(Catalog::inspect(snapshot, c)?),
            file,
            book,
        })
    }
    /// Read a profile hint for the independent single-branch rebase planner.
    pub fn dependents(catalog: &Catalog, dir: &Path) -> Result<Vec<String>> {
        let common = &catalog.snapshot().location.common_dir;
        let Some(head) = catalog.head() else {
            return Ok(vec![]);
        };
        let book = Book::load(
            &dir.join(format!(
                "{}.json",
                hash(common.as_os_str().as_encoded_bytes())
            )),
            common,
        )?;
        let mut names = vec![];
        for s in book.stacks {
            let mut include = s.base == head.reference;
            for n in s.nodes {
                if include {
                    names.push(n.reference)
                } else if n.reference == head.reference {
                    include = true
                }
            }
        }
        Ok(names)
    }
    pub fn stacks(&self) -> &[Stack] {
        &self.book.stacks
    }
    pub fn pending(&self) -> Option<&Record> {
        self.book.pending.as_ref()
    }
    pub fn history(&self) -> &[Record] {
        &self.book.history
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn checkpoint(&self) -> Option<&Draft> {
        self.book.checkpoint.as_ref()
    }
    fn tip(&self, r: &str) -> Result<&str> {
        Ok(&self
            .catalog
            .get(r)
            .filter(|e| e.local() && full(&e.tip))
            .ok_or(Issue::Missing)?
            .tip)
    }
    pub fn current(&self) -> Result<()> {
        if Book::load(&self.file, &self.book.common)? != self.book {
            return Err(Failure::Stale.into());
        }
        Ok(())
    }
    pub fn propose(&self, id: u64, edit: Edit, c: &Cancel) -> Result<Proposal> {
        if self.pending().is_some() || self.checkpoint().is_some() {
            return Err(Failure::Recovery.into());
        }
        let mut after = self.book.clone();
        after.revision += 1;
        let key = after.revision;
        if let Edit::Create { name, base } = edit {
            let recorded = self.tip(&base)?.into();
            after.stacks.push(Stack {
                id: key,
                name,
                base,
                recorded,
                nodes: vec![],
            });
        } else {
            let pos = after
                .stacks
                .iter()
                .position(|s| s.id == id)
                .ok_or(Issue::Missing)?;
            let stack = &mut after.stacks[pos];
            match edit {
                Edit::Forget => {
                    after.stacks.remove(pos);
                }
                Edit::MoveLeaf(target) if target != id => {
                    let node = stack.nodes.pop().ok_or(Issue::Missing)?;
                    if self.tip(&node.reference)? != node.tip {
                        return Err(Failure::Stale.into());
                    }
                    let dest = after
                        .stacks
                        .iter_mut()
                        .find(|s| s.id == target)
                        .ok_or(Issue::Missing)?;
                    let parent = dest.nodes.last().map_or(&dest.base, |n| &n.reference);
                    if self
                        .catalog
                        .relation(self.tip(parent)?, &node.tip, c)?
                        .bases
                        .len()
                        != 1
                    {
                        return Err(Issue::History);
                    }
                    dest.nodes.push(node)
                }
                Edit::Split { index, name } if index > 0 && index < stack.nodes.len() => {
                    let nodes = stack.nodes.split_off(index);
                    let base = stack.base.clone();
                    let recorded = self.tip(&base)?.to_owned();
                    after.stacks.push(Stack {
                        id: key,
                        name,
                        base,
                        recorded,
                        nodes,
                    });
                }
                Edit::Rename(n) => stack.name = n,
                Edit::Remove(i) if i < stack.nodes.len() => {
                    stack.nodes.remove(i);
                }
                Edit::Adopt { branch, index } if index <= stack.nodes.len() => {
                    let parent = if index == 0 {
                        &stack.base
                    } else {
                        &stack.nodes[index - 1].reference
                    };
                    let tip = self.tip(&branch)?.to_owned();
                    let relation = self.catalog.relation(self.tip(parent)?, &tip, c)?;
                    let [boundary] = relation.bases.as_slice() else {
                        return Err(Issue::History);
                    };
                    stack.nodes.insert(
                        index,
                        Node {
                            id: key,
                            reference: branch,
                            boundary: boundary.clone(),
                            tip,
                        },
                    );
                }
                _ => return Err(Issue::Missing),
            }
        }
        validate_stacks(&after.stacks)?;
        Ok(Proposal {
            catalog: self.catalog.clone(),
            before: self.book.clone(),
            after,
        })
    }
    pub fn accept(&self, proposal: &Proposal, c: &Cancel) -> Result<()> {
        let _lease = Lease::take(&self.catalog.snap.location)?;
        if !Arc::ptr_eq(&self.catalog, &proposal.catalog) || self.book != proposal.before {
            return Err(Failure::Stale.into());
        }
        self.catalog
            .fresh(&Backend::inspect(&self.catalog.snap, c)?)?;
        self.book.save(&self.file, &proposal.after)
    }
    /// Relationships in declared order, with None for a missing endpoint.
    /// Only for inspection of this snapshot. Publication repeats its own checks.
    pub fn relationships(&self, id: u64, c: &Cancel) -> Result<Vec<Option<Relationship>>> {
        c.check()?;
        let stack = self
            .stacks()
            .iter()
            .find(|s| s.id == id)
            .ok_or(Issue::Missing)?;
        let tips: Vec<_> = std::iter::once(&stack.base)
            .chain(stack.nodes.iter().map(|n| &n.reference))
            .map(|name| self.tip(name).ok())
            .collect();
        let backend = Backend::inspect(&self.catalog.snap, c)?;
        backend.config()?;
        // Only validated, full object IDs reach rev-parse. Verify the exact
        // ordered response so a missing object or a peeled tag cannot pass.
        let commits: Vec<_> = tips
            .iter()
            .flatten()
            .map(|id| format!("{id}^{{commit}}"))
            .collect();
        if !commits.is_empty() {
            let mut args = vec!["rev-parse", "--revs-only", "--end-of-options"];
            args.extend(commits.iter().map(String::as_str));
            let out = backend.run(&args, &[])?;
            if !text(&out)?.lines().eq(tips.iter().flatten().copied()) {
                return Err(Issue::History);
            }
        }
        tips.windows(2)
            .map(|pair| {
                c.check()?;
                match pair {
                    [Some(left), Some(right)] => {
                        compare::relationship(&backend, (*left).into(), (*right).into()).map(Some)
                    }
                    _ => Ok(None),
                }
            })
            .collect()
    }

    pub fn health(&self, id: u64, c: &Cancel) -> Result<Vec<Health>> {
        let s = self
            .stacks()
            .iter()
            .find(|s| s.id == id)
            .ok_or(Issue::Missing)?;
        let relations = self.relationships(id, c)?;
        let mut rows = vec![];
        for (i, n) in s.nodes.iter().enumerate() {
            c.check()?;
            let parent = s.parent(i).ok_or(Issue::Missing)?;
            let child = self.catalog.get(&n.reference);
            let mut count = None;
            let state = match (self.tip(parent), self.tip(&n.reference)) {
                (_, Err(_)) => "Missing branch",
                (Err(_), _) => "Missing parent",
                (Ok(p), Ok(t)) => {
                    let r = relations[i].as_ref().ok_or(Issue::History)?;
                    count = Some(r.only_right);
                    if t != n.tip && self.catalog.relation(&n.tip, t, c)?.only_left != 0 {
                        "Child rewritten"
                    } else if p != n.boundary
                        && self.catalog.relation(&n.boundary, p, c)?.only_left != 0
                    {
                        "Parent rewritten"
                    } else if p != n.boundary {
                        "Parent moved"
                    } else if r.only_left != 0 {
                        "Diverged"
                    } else if r.only_right == 0 {
                        "Empty"
                    } else if t != n.tip {
                        "New commits"
                    } else {
                        "Aligned"
                    }
                }
            };
            rows.push(Health {
                reference: n.reference.clone(),
                parent: parent.into(),
                state,
                count,
                occupied: child.is_some_and(|e| e.occupied || e.current),
                published: child.is_some_and(|e| {
                    !e.upstream.is_empty()
                        || self
                            .catalog
                            .entries()
                            .iter()
                            .any(|r| r.remote() && r.tip == e.tip)
                }),
            });
        }
        Ok(rows)
    }
    pub fn compare(
        &self,
        id: u64,
        index: usize,
        cumulative: bool,
        c: &Cancel,
    ) -> Result<crate::branches::Comparison> {
        let s = self
            .stacks()
            .iter()
            .find(|s| s.id == id)
            .ok_or(Issue::Missing)?;
        let parent = s.parent(index).ok_or(Issue::Missing)?;
        self.catalog.compare(
            if cumulative { &s.base } else { parent },
            &s.nodes[index].reference,
            false,
            c,
        )
    }
}
pub use replay::{Draft, Order, Plan};

impl Workspace {
    /// Export a completed receipt first. Never delete its object protection.
    pub fn archive(&self, id: u64, c: &Cancel) -> Result<()> {
        let _lease = Lease::take(&self.catalog.snap.location)?;
        self.current()?;
        if self.pending().is_some() || self.checkpoint().is_some() {
            return Err(Failure::Recovery.into());
        }
        let mut next = self.book.clone();
        let index = next
            .history
            .iter()
            .position(|r| r.id == id && r.published)
            .ok_or(Issue::Missing)?;
        let record = next.history.remove(index);
        let b = Backend::inspect(&self.catalog.snap, c)?;
        replay::verify_backups(&b, &record)?;
        let dir = self.file.with_extension("archive");
        fs::create_dir_all(&dir)?;
        if !dir.symlink_metadata()?.is_dir() {
            return Err(Failure::Recovery.into());
        }
        let path = dir.join(format!("{id}.json"));
        let data =
            serde_json::to_vec(&(1, &self.book.common, record)).map_err(|_| Failure::Recovery)?;
        if path.try_exists()? {
            let m = path.symlink_metadata()?;
            if !m.is_file() || m.len() != data.len() as u64 || fs::read(&path)? != data {
                return Err(Failure::Recovery.into());
            }
        } else {
            if fs::read_dir(&dir)?.take(256).count() >= 256 {
                return Err(Issue::RecoveryFull);
            }
            let mut f = tempfile::NamedTempFile::new_in(&dir)?;
            f.write_all(&data)?;
            f.as_file().sync_all()?;
            f.persist_noclobber(&path).map_err(|_| Failure::Recovery)?;
        }
        #[cfg(unix)]
        fs::File::open(&dir)?.sync_all()?;
        c.check()?;
        next.revision += 1;
        self.book.save(&self.file, &next)
    }
}
