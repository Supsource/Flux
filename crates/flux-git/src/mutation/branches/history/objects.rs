use super::*;
use crate::{Change, Repository};
use std::path::PathBuf;

/// Read-only history previews. Mutable tags, reachability and selections are
/// always derived from the requesting checkout's current catalog.
#[derive(Default)]
pub struct CommitCache(std::sync::Mutex<std::collections::VecDeque<CachedCommit>>);
struct CachedCommit {
    family: PathBuf,
    id: gix::ObjectId,
    bytes: Arc<Vec<u8>>,
}
impl CommitCache {
    fn read(
        &self,
        g: &gix::Repository,
        family: &std::path::Path,
        id: &str,
    ) -> Result<Arc<Vec<u8>>> {
        let key = gix::ObjectId::from_hex(id.as_bytes()).map_err(|_| Issue::Missing)?;
        let cached = self.0.lock().ok().and_then(|q| {
            q.iter()
                .find(|e| e.family == family && e.id == key)
                .map(|e| e.bytes.clone())
        });
        if let Some(bytes) = cached {
            let h = g.find_header(key).map_err(|_| Issue::Missing)?;
            if h.kind() != gix::object::Kind::Commit || h.size() != bytes.len() as u64 {
                return Err(Issue::Missing);
            }
            return Ok(bytes);
        }
        let bytes = Arc::new(object(g, id, gix::object::Kind::Commit)?);
        if bytes.len() <= 65536
            && gix::objs::compute_hash(key.kind(), gix::object::Kind::Commit, &bytes)
                .is_ok_and(|oid| oid == key)
            && let Ok(mut q) = self.0.lock()
        {
            if q.len() >= 32 {
                q.pop_front();
            }
            q.push_back(CachedCommit {
                family: family.into(),
                id: key,
                bytes: bytes.clone(),
            });
        }
        Ok(bytes)
    }
}
pub struct Detail {
    pub tree: String,
    pub parents: Vec<String>,
    pub author: String,
    pub committer: String,
    pub message: String,
    pub signature: bool,
    pub tags: Vec<Tag>,
}
#[derive(Clone)]
pub struct Tag {
    pub name: String,
    pub raw: String,
    pub annotation: Option<String>,
}
pub struct Item {
    pub name: PathBuf,
    pub id: String,
    pub mode: u32,
}
pub enum TagEdit {
    Create { commit: String, message: String },
    Delete { expected: String },
}

pub(super) fn object(g: &gix::Repository, id: &str, kind: gix::object::Kind) -> Result<Vec<u8>> {
    let key = gix::ObjectId::from_hex(id.as_bytes()).map_err(|_| Issue::Missing)?;
    if g.find_header(key).map_err(|_| Issue::Missing)?.size() > 1024 * 1024 {
        return Err(Failure::OutputLimit.into());
    }
    let mut obj = g.find_object(key).map_err(|_| Issue::Missing)?;
    if obj.kind != kind {
        return Err(Issue::Missing);
    }
    Ok(std::mem::take(&mut obj.data))
}
impl Catalog {
    pub fn detail(&self, id: &str, c: &Cancel) -> Result<Detail> {
        self.read_detail(id, c, None)
    }
    pub fn cached_detail(&self, id: &str, c: &Cancel, cache: &CommitCache) -> Result<Detail> {
        self.read_detail(id, c, Some(cache))
    }
    fn read_detail(&self, id: &str, c: &Cancel, cache: Option<&CommitCache>) -> Result<Detail> {
        let repo = Repository::open(&self.snap.location.root, c)?;
        if repo.location() != self.snap.location.as_ref() {
            return Err(Failure::Stale.into());
        }
        let g = repo.inner.to_thread_local();
        let raw = match cache {
            Some(cache) => cache.read(&g, &self.snap.location.common_dir, id)?,
            None => Arc::new(object(&g, id, gix::object::Kind::Commit)?),
        };
        let data = String::from_utf8_lossy(&raw);
        let (header, msg) = data.split_once("\n\n").ok_or(Issue::History)?;
        let field = |k: &str| {
            header
                .lines()
                .find_map(|l| l.strip_prefix(k))
                .unwrap_or("")
                .to_string()
        };
        let tree = field("tree ");
        let parents: Vec<_> = header
            .lines()
            .filter_map(|l| l.strip_prefix("parent ").map(String::from))
            .collect();
        if !oid(&tree) || parents.len() > 128 || parents.iter().any(|p| !oid(p)) {
            return Err(Issue::History);
        }
        let mut tags = vec![];
        for e in self
            .entries()
            .iter()
            .filter(|e| e.tip == id && e.reference.starts_with("refs/tags/"))
            .take(32)
        {
            c.check()?;
            let Some(r) = self
                .snap
                .metadata
                .references
                .iter()
                .find(|r| r.name == e.reference.as_bytes())
            else {
                continue;
            };
            let raw = r.target.0.clone();
            let annotation = if raw != id {
                let bytes = object(&g, &raw, gix::object::Kind::Tag)?;
                Some(String::from_utf8_lossy(&bytes).chars().take(4096).collect())
            } else {
                None
            };
            tags.push(Tag {
                name: e.name().into(),
                raw,
                annotation,
            })
        }
        Ok(Detail {
            tree,
            parents,
            author: field("author "),
            committer: field("committer "),
            message: msg.into(),
            signature: header
                .lines()
                .any(|l| l.starts_with("gpgsig ") || l.starts_with("gpgsig-sha256 ")),
            tags,
        })
    }
    pub fn directory(&self, tree: &str, c: &Cancel) -> Result<Vec<Item>> {
        if !oid(tree) {
            return Err(Issue::Missing);
        }
        let b = Backend::inspect(&self.snap, c)?;
        let bytes = b.run(&["ls-tree", "-z", tree, "--"], &[])?;
        let mut items = vec![];
        for line in bytes.split(|v| *v == 0).filter(|l| !l.is_empty()) {
            c.check()?;
            let pos = line.iter().position(|v| *v == 9).ok_or(Issue::History)?;
            let mut h = text(&line[..pos])?.split_whitespace();
            let mode = u32::from_str_radix(h.next().ok_or(Issue::History)?, 8)
                .map_err(|_| Issue::History)?;
            let id = h.nth(1).filter(|v| oid(v)).ok_or(Issue::History)?.into();
            let name = gix::path::from_bstr(gix::bstr::BStr::new(&line[pos + 1..]))
                .map_err(|_| Issue::History)?
                .into_owned();
            crate::diff::endpoints::validate(&name)?;
            if items.len() >= 20000 {
                return Err(Failure::OutputLimit.into());
            }
            items.push(Item { name, id, mode });
        }
        Ok(items)
    }
    pub fn changes(
        self: &Arc<Self>,
        id: &str,
        parent: usize,
        c: &Cancel,
    ) -> Result<FileComparison> {
        let d = self.detail(id, c)?;
        let base = if d.parents.is_empty() && parent == 0 {
            "--root"
        } else {
            d.parents.get(parent).ok_or(Issue::History)?
        };
        let b = Backend::inspect(&self.snap, c)?;
        let raw = b.run(
            &[
                "diff-tree",
                "--no-commit-id",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--no-abbrev",
                "--raw",
                "-r",
                "-z",
                base,
                id,
                "--",
            ],
            &[],
        )?;
        Ok(self.historical(
            if base == "--root" { "Empty tree" } else { base },
            id,
            compare::parse(&raw, c)?,
        ))
    }
    fn historical(self: &Arc<Self>, from: &str, to: &str, files: Vec<Delta>) -> FileComparison {
        FileComparison {
            catalog: self.clone(),
            from: from.into(),
            to: to.into(),
            files,
            relative: false,
        }
    }
    pub fn preview_file(
        self: &Arc<Self>,
        commit: &str,
        dir: &std::path::Path,
        item: &Item,
    ) -> Result<FileComparison> {
        let path = dir.join(&item.name);
        crate::diff::endpoints::validate(&path)?;
        if !oid(commit) || !oid(&item.id) || item.mode == 0o40000 {
            return Err(Issue::Missing);
        }
        Ok(self.historical(
            "File",
            commit,
            vec![Delta {
                path,
                change: Change::Added,
                ids: [String::new(), item.id.clone()],
                modes: [0, item.mode],
            }],
        ))
    }
    pub fn tag(&self, name: &str, edit: TagEdit, c: &Cancel) -> Result<()> {
        if self.entries().iter().any(|e| e.tip.len() != 40) {
            return Err(Failure::Unsupported.into());
        }
        let _lease = Lease::take(&self.snap.location)?;
        let b = Backend::new(&self.snap, c)?;
        self.fresh(&b)?;
        if name.is_empty()
            || name.len() > 240
            || name.starts_with('-')
            || name.starts_with("refs/")
            || name.contains(char::is_control)
            || name.contains(char::is_whitespace)
        {
            return Err(Issue::Name);
        }
        let r = format!("refs/tags/{name}");
        b.run(&["check-ref-format", &r], &[])
            .map_err(|_| Issue::Name)?;
        let operation = match edit {
            TagEdit::Delete { expected } => {
                if !oid(&expected)
                    || self.get(&r).is_none()
                    || !self
                        .snap
                        .metadata
                        .references
                        .iter()
                        .any(|v| v.name == r.as_bytes() && v.target.0 == expected)
                {
                    return Err(Failure::Stale.into());
                }
                format!("delete {r} {expected}")
            }
            TagEdit::Create { commit, message } => {
                if !oid(&commit) {
                    return Err(Issue::Missing);
                }
                self.resolve(&b, &commit)?;
                let cfg = b.config()?;
                if ["tag.gpgsign", "tag.forcesignannotated"].iter().any(|k| {
                    cfg.get(*k)
                        .is_some_and(|v| !matches!(v.as_str(), "false" | "no" | "0" | "off"))
                }) {
                    return Err(Failure::Signing.into());
                }
                if self
                    .snap
                    .metadata
                    .references
                    .iter()
                    .any(|v| String::from_utf8_lossy(&v.name).to_lowercase() == r.to_lowercase())
                {
                    return Err(Issue::Collision);
                }
                let tag = if message.is_empty() {
                    commit
                } else {
                    if message.len() > 65536
                        || message.trim().is_empty()
                        || message.contains('\0')
                        || message.contains("-----BEGIN ")
                    {
                        return Err(Failure::Message.into());
                    }
                    let p = super::super::super::CommitInfo::read(&self.snap, c)?.committer;
                    if !p.valid() {
                        return Err(Failure::Identity.into());
                    }
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_err(|_| Failure::Identity)?
                        .as_secs();
                    let data = format!(
                        "object {commit}\ntype commit\ntag {name}\ntagger {} <{}> {now} +0000\n\n{message}\n",
                        p.name, p.email
                    );
                    text(&b.run(&["mktag"], data.as_bytes())?)?
                        .trim()
                        .to_owned()
                };
                if !oid(&tag) {
                    return Err(Issue::History);
                }
                format!("create {r} {tag}")
            }
        };
        self.transaction(&b, &operation, &r)
    }
}
