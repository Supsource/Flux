use super::*;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Movement {
    pub reference: String,
    pub previous: String,
    pub id: String,
    pub actor: String,
    pub time: String,
    pub message: String,
}
pub struct Movements {
    pub rows: Vec<Movement>,
    pub truncated: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stash {
    pub id: String,
    pub base: String,
    pub index: String,
    pub extra: Option<String>,
    pub subject: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Combined,
    Staged,
    Unstaged,
    Untracked,
}
impl Catalog {
    pub fn movements(&self, reference: &str, c: &Cancel) -> Result<Movements> {
        let l = &self.snap.location;
        let root = match reference {
            "HEAD" => &l.git_dir,
            "refs/stash" => &l.common_dir,
            r if self.get(r).is_some_and(Entry::local) => &l.common_dir,
            _ => return Err(Issue::Missing),
        };
        let mut path = root.clone();
        for part in std::iter::once("logs").chain(reference.split('/')) {
            if part.is_empty() || part == "." || part == ".." || part.contains('\\') {
                return Err(Issue::Name);
            }
            path.push(part);
            if path.is_symlink() {
                return Err(Failure::Unsupported.into());
            }
        }
        let mut rows = Vec::new();
        let Some(mut f) = super::super::super::regular(&path)? else {
            return Ok(Movements {
                rows,
                truncated: false,
            });
        };
        let size = f.metadata()?.len();
        let offset = size.saturating_sub(4 * 1024 * 1024);
        f.seek(std::io::SeekFrom::Start(offset))?;
        let mut data = vec![];
        f.take(size - offset).read_to_end(&mut data)?;
        if data.len() as u64 != size - offset || (!data.is_empty() && !data.ends_with(b"\n")) {
            return Err(Failure::Stale.into());
        }
        let mut truncated = offset != 0;
        if offset != 0 {
            let n = data
                .iter()
                .position(|v| *v == 10)
                .ok_or(Failure::OutputLimit)?;
            data.drain(..=n);
        }
        for line in data.rsplit(|v| *v == 10).filter(|v| !v.is_empty()) {
            c.check()?;
            if rows.len() == 2048 {
                truncated = true;
                break;
            }
            let r = gix::refs::file::log::LineRef::from_bytes(line).map_err(|_| Issue::History)?;
            let sig = r.signature;
            rows.push(Movement {
                reference: reference.into(),
                previous: r.previous_oid.to_string(),
                id: r.new_oid.to_string(),
                actor: format!("{} <{}>", sig.name, sig.email),
                time: sig.time.to_string(),
                message: r.message.to_string().chars().take(512).collect(),
            })
        }
        Ok(Movements { rows, truncated })
    }
    pub fn stash(&self, id: &str, c: &Cancel) -> Result<Stash> {
        let d = self.detail(id, c)?;
        let (base, index, extra) = match d.parents.as_slice() {
            [base, index] => (base, index, None),
            [base, index, extra] if self.detail(extra, c)?.parents.is_empty() => {
                (base, index, Some(extra.clone()))
            }
            _ => return Err(Issue::History),
        };
        if self.detail(index, c)?.parents.as_slice() != std::slice::from_ref(base) {
            return Err(Issue::History);
        }
        Ok(Stash {
            id: id.into(),
            base: base.clone(),
            index: index.clone(),
            extra,
            subject: d
                .message
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(384)
                .collect(),
        })
    }
    pub fn stash_diff(
        self: &Arc<Self>,
        id: &str,
        layer: Layer,
        c: &Cancel,
    ) -> Result<FileComparison> {
        let s = self.stash(id, c)?;
        match layer {
            Layer::Combined => self.changes(id, 0, c),
            Layer::Staged => self.changes(&s.index, 0, c),
            Layer::Unstaged => self.changes(id, 1, c),
            Layer::Untracked => self.changes(&s.extra.ok_or(Issue::Missing)?, 0, c),
        }
    }
}
pub(in crate::mutation) fn namespace(b: &Backend) -> String {
    recovery_namespace(&b.loc.git_dir)
}
pub(in crate::mutation) fn recovery_namespace(dir: &std::path::Path) -> String {
    let hash = Sha256::digest(dir.as_os_str().as_encoded_bytes());
    let key: String = hash.iter().map(|v| format!("{v:02x}")).collect();
    format!("refs/flux/recovery/{key}/")
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    pub reference: String,
    pub saved: String,
    pub outcome: String,
    pub operation: String,
    pub started: u128,
    pub target: String,
}
impl Catalog {
    pub fn records(&self, c: &Cancel) -> Result<Vec<Record>> {
        let b = Backend::inspect(&self.snap, c)?;
        let prefix = namespace(&b);
        let out = b.run(
            &[
                "for-each-ref",
                "--sort=-refname",
                "--count=33",
                "--format=%(refname) %(objectname) %(symref)",
                &prefix,
            ],
            &[],
        )?;
        let mut rows = vec![];
        for line in text(&out)?.lines() {
            let (name, rest) = line.split_once(' ').ok_or(Issue::History)?;
            let saved = rest
                .strip_suffix(' ')
                .filter(|v| oid(v))
                .ok_or(Issue::History)?;
            let fields: Vec<_> = name
                .strip_prefix(&prefix)
                .ok_or(Issue::History)?
                .split('-')
                .collect();
            let [time, operation, outcome, target, ..] = fields.as_slice() else {
                return Err(Issue::History);
            };
            if fields.len() > 5
                || fields
                    .get(4)
                    .is_some_and(|digest| digest.len() != 64 || !oid(digest))
                || !oid(target)
                || !matches!(*outcome, "pending" | "complete" | "partial" | "uncertain")
                || !operation.chars().all(|c| c.is_ascii_alphabetic())
            {
                return Err(Issue::History);
            }
            rows.push(Record {
                reference: name.into(),
                saved: saved.into(),
                started: time.parse().map_err(|_| Issue::History)?,
                outcome: (*outcome).into(),
                operation: (*operation).into(),
                target: (*target).into(),
            });
        }
        Ok(rows)
    }
}
impl Catalog {
    /// Retire only a completed, explicitly reviewed anchor. Never expire pending work.
    pub fn release_record(&self, record: &Record, c: &Cancel) -> Result<()> {
        let _lease = Lease::take(&self.snap.location)?;
        let b = Backend::new(&self.snap, c)?;
        self.fresh(&b)?;
        if record.outcome != "complete" || !self.records(c)?.contains(record) {
            return Err(Failure::Stale.into());
        }
        self.transaction(
            &b,
            &format!("delete {} {}", record.reference, record.saved),
            &record.reference,
        )
    }
}

/// Current observations only. They cannot prove which writer made a change.
pub struct Observation {
    pub head: String,
    pub matches_target: bool,
    pub index_tree: String,
    pub listed_stash: bool,
    pub changed_paths: usize,
}
impl Catalog {
    pub fn observe_record(&self, reference: &str, saved: &str, c: &Cancel) -> Result<Observation> {
        let record = self
            .records(c)?
            .into_iter()
            .find(|r| r.reference == reference && r.saved == saved)
            .ok_or(Failure::Stale)?;
        self.detail(&record.saved, c)?;
        let fresh = crate::Repository::open(&self.snap.location.root, c)?.snapshot(
            0,
            Default::default(),
            c,
        )?;
        if fresh.location != self.snap.location {
            return Err(Failure::Stale.into());
        }
        let b = Backend::new(&fresh, c)?;
        b.config()?;
        let head = fresh
            .metadata
            .head
            .commit()
            .ok_or(Issue::Missing)?
            .id
            .0
            .clone();
        let index_tree = Sandbox::new(&b, true)?.tree()?;
        let listed_stash = self
            .movements("refs/stash", c)?
            .rows
            .iter()
            .any(|m| m.id == record.saved);
        let changed_paths = fresh
            .status
            .as_ref()
            .and_then(|v| v.files.as_ref())
            .ok_or(Failure::Unsupported)?
            .len();
        Ok(Observation {
            matches_target: head == record.target,
            head,
            index_tree,
            listed_stash,
            changed_paths,
        })
    }
}
