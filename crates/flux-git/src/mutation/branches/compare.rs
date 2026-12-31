use super::*;
use crate::{Change, ObjectId, Repository, diff};
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Relationship {
    pub left: String,
    pub right: String,
    pub only_left: u64,
    pub only_right: u64,
    pub bases: Vec<String>,
}
impl Relationship {
    pub fn label(&self) -> &'static str {
        match (self.only_left, self.only_right, self.bases.len()) {
            (_, _, 0) => "Unrelated histories",
            (_, _, 2..) => "Multiple merge bases",
            (0, 0, _) => "Identical tips",
            (_, 0, _) => "Already integrated",
            (0, _, _) => "Fast-forward",
            _ => "Diverged",
        }
    }
}
pub struct Summary {
    pub right: bool,
    pub id: String,
    pub subject: String,
    pub author: String,
    pub time: String,
}
pub struct Delta {
    pub path: PathBuf,
    pub change: Change,
    pub(super) ids: [String; 2],
    pub(super) modes: [u32; 2],
}
/// Immutable file endpoints shared by branch comparisons, historical changes and previews.
pub struct FileComparison {
    pub(super) catalog: Arc<Catalog>,

    pub from: String,
    pub to: String,
    pub relative: bool,
    pub files: Vec<Delta>,
}
pub struct Comparison {
    pub delta: Arc<FileComparison>,
    pub relationship: Relationship,
    pub commits: Vec<Summary>,
    pub offset: usize,
}
impl std::ops::Deref for Comparison {
    type Target = FileComparison;
    fn deref(&self) -> &FileComparison {
        &self.delta
    }
}
fn bases(b: &Backend, left: &str, right: &str) -> Result<Vec<String>> {
    let mut cmd = b.cmd(&["merge-base", "--all", left, right]);
    let (status, out) = Running::start(&mut cmd, Policy::Commit, &b.cancel)?.transfer(|| {});
    if matches!(status, Err(crate::Error::Command(Some(1)))) && out.is_empty() {
        return Ok(vec![]);
    }
    status?;
    text(&out)?
        .lines()
        .map(|v| {
            if oid(v) {
                Ok(v.into())
            } else {
                Err(Issue::History)
            }
        })
        .collect()
}
pub(super) fn relationship(b: &Backend, left: String, right: String) -> Result<Relationship> {
    let remote::Divergence::Counts { ahead, behind } = remote::counts(b, &left, &right)? else {
        return Err(Issue::History);
    };
    // In a complete graph, an empty exclusive side proves that its tip
    // is the unique best common ancestor. Divergence still needs --all.
    let bases = if ahead == 0 {
        vec![left.clone()]
    } else if behind == 0 {
        vec![right.clone()]
    } else {
        bases(b, &left, &right)?
    };
    Ok(Relationship {
        left,
        right,
        only_left: ahead,
        only_right: behind,
        bases,
    })
}
impl Catalog {
    fn cached_relation(&self, b: &Backend, from: &str, to: &str) -> Result<Relationship> {
        let left = self.resolve(b, from)?;
        let right = self.resolve(b, to)?;
        if let Ok(cache) = self.relationship.lock()
            && let Some(r) = cache.as_ref()
            && r.left == left
            && r.right == right
            && !b.loc.common_dir.join("shallow").try_exists()?
            && !b.loc.common_dir.join("info/grafts").try_exists()?
        {
            return Ok(r.clone());
        }
        let r = relationship(b, left, right)?;
        if let Ok(mut cache) = self.relationship.lock() {
            *cache = Some(r.clone())
        }
        Ok(r)
    }
    pub fn relation(&self, from: &str, to: &str, c: &Cancel) -> Result<Relationship> {
        let b = Backend::inspect(&self.snap, c)?;
        b.config()?;
        self.cached_relation(&b, from, to)
    }
    pub fn compare(
        self: &Arc<Self>,
        from: &str,
        to: &str,
        relative: bool,
        c: &Cancel,
    ) -> Result<Comparison> {
        let b = Backend::inspect(&self.snap, c)?;
        b.config()?;
        let r = self.cached_relation(&b, from, to)?;
        let start = if relative {
            let [base] = r.bases.as_slice() else {
                return Err(Issue::History);
            };
            base
        } else {
            &r.left
        };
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
                start,
                &r.right,
                "--",
            ],
            &[],
        )?;
        let files = parse(&raw, c)?;
        let commits = page(&b, &r, 0)?;
        self.resolve(&b, from)?;
        self.resolve(&b, to)?;
        Ok(Comparison {
            relationship: r,
            delta: Arc::new(FileComparison {
                catalog: self.clone(),
                from: from.into(),
                to: to.into(),
                relative,
                files,
            }),
            commits,
            offset: 0,
        })
    }
}
fn page(b: &Backend, r: &Relationship, offset: usize) -> Result<Vec<Summary>> {
    let raw = b.run(
        &[
            "log",
            "--no-show-signature",
            "--no-decorate",
            "--no-notes",
            "--no-patch",
            "--left-right",
            "--max-count=40",
            &format!("--skip={offset}"),
            "--format=%m%H%x00%as%x00%an%x00%s",
            &format!("{}...{}", r.left, r.right),
            "--",
        ],
        &[],
    )?;
    raw.split(|v| *v == 10)
        .filter(|v| !v.is_empty())
        .map(|line| {
            let mut parts = line.split(|v| *v == 0);
            let mut next = || parts.next().ok_or(Issue::History);
            let mark = text(next()?)?;
            let id = mark.get(1..).filter(|s| oid(s)).ok_or(Issue::History)?;
            Ok(Summary {
                right: mark.starts_with('>'),
                id: id.into(),
                time: text(next()?)?.into(),
                author: String::from_utf8_lossy(next()?).into_owned(),
                subject: String::from_utf8_lossy(next()?).chars().take(320).collect(),
            })
        })
        .collect()
}
impl Comparison {
    pub fn page(&self, offset: usize, c: &Cancel) -> Result<Vec<Summary>> {
        let b = Backend::inspect(&self.catalog.snap, c)?;
        b.config()?;
        self.catalog.resolve(&b, &self.from)?;
        self.catalog.resolve(&b, &self.to)?;
        page(&b, &self.relationship, offset)
    }
}
impl FileComparison {
    pub fn matches_refs(&self, s: &crate::Snapshot) -> bool {
        self.catalog.snap.location == s.location && self.catalog.snap.metadata == s.metadata
    }
    pub fn file(
        &self,
        index: usize,
        ignore: bool,
        c: &Cancel,
    ) -> crate::Result<diff::ComparisonResult> {
        let delta = self.files.get(index).ok_or(crate::Error::Invalid)?;
        let s = &self.catalog.snap;
        let repo = Repository::open(&s.location.root, c)?;
        if repo.location() != s.location.as_ref()
            || repo.metadata(c)?.references != s.metadata.references
        {
            return Err(crate::Error::Changed);
        }
        let g = repo.inner.to_thread_local();
        let mut files = [0, 1].map(|i| diff::Metadata {
            digest: None,
            endpoint: diff::Endpoint::Commit,
            path: delta.path.clone(),
            id: (delta.modes[i] != 0).then(|| ObjectId(delta.ids[i].clone())),
            mode: (delta.modes[i] != 0).then_some(delta.modes[i]),
            size: None,
        });
        let mut data = [vec![], vec![]];
        let mut special = None;
        for (i, m) in files.iter_mut().enumerate() {
            c.check()?;
            let Some(id) = &m.id else { continue };
            if m.mode == Some(0o160000) {
                special = Some(diff::Body::Submodule);
                break;
            }
            let id = gix::ObjectId::from_hex(id.0.as_bytes()).map_err(|_| crate::Error::Invalid)?;
            let header = g.find_header(id)?;
            m.size = Some(header.size());
            if header.size() > diff::MAX_BYTES as u64 {
                special = Some(diff::Body::Limited(diff::Limit::Bytes));
                break;
            }
            data[i] = g.find_blob(id)?.take_data()
        }
        let [a, b] = data;
        let body = match special {
            Some(v) => v,
            None => diff::compute(a, b, ignore, c)?,
        };
        Ok(diff::ComparisonResult {
            request: diff::Request::new(s, delta.path.clone(), diff::Comparison::Combined, ignore),
            files,
            changes: [delta.change, Change::Clean],
            body,
        })
    }
}

pub(super) fn parse(raw: &[u8], c: &Cancel) -> Result<Vec<Delta>> {
    let mut rows = raw.split(|v| *v == 0);
    let mut files = vec![];
    while let Some(h) = rows.next().filter(|h| !h.is_empty()) {
        c.check()?;
        let mut it = text(h)?.trim_start_matches(':').split(' ');
        let mut next = || it.next().ok_or(Issue::History);
        let modes = [next()?, next()?].map(|m| u32::from_str_radix(m, 8).unwrap_or_default());
        let ids = [next()?.to_owned(), next()?.to_owned()];
        if !ids.iter().all(|s| oid(s)) {
            return Err(Issue::History);
        }
        let change = match next()? {
            "A" => Change::Added,
            "D" => Change::Deleted,
            "M" => Change::Modified,
            "T" => Change::Type,
            _ => return Err(Issue::History),
        };
        let path = gix::path::from_bstr(gix::bstr::BStr::new(rows.next().ok_or(Issue::History)?))
            .map_err(|_| Issue::History)?
            .into_owned();
        diff::endpoints::validate(&path)?;
        files.push(Delta {
            path,
            change,
            ids,
            modes,
        });
    }
    Ok(files)
}
