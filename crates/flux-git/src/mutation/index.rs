use super::*;
use crate::{
    Change,
    diff::{self, ComparisonResult, Endpoint},
};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Stage,
    Unstage,
}

#[derive(PartialEq, Eq)]
pub(super) struct Disk {
    pub mode: u32,
    pub bytes: Vec<u8>,
}
pub(super) fn disk(l: &Location, path: &Path, c: &Cancel) -> Result<Disk> {
    diff::endpoints::validate(path)?;
    let mut m = diff::Metadata {
        endpoint: Endpoint::Worktree,
        path: path.to_owned(),
        id: None,
        mode: None,
        size: None,
        digest: None,
    };
    let bytes = match diff::endpoints::worktree(&l.root, &mut m, c) {
        Ok(bytes) => bytes,
        Err(Error::Io(io::ErrorKind::NotFound)) => {
            return Ok(Disk {
                mode: 0,
                bytes: vec![],
            });
        }
        Err(e) => return Err(e.into()),
    };
    if m.size != Some(bytes.len() as u64) {
        return Err(Failure::Unsupported);
    }
    Ok(Disk {
        mode: m.mode.ok_or(Failure::Unsupported)?,
        bytes,
    })
}
pub struct Files {
    s: Arc<Snapshot>,
    direction: Direction,
    paths: Vec<PathBuf>,
    expected: Vec<Disk>,
}
impl Files {
    pub fn prepare(
        s: Arc<Snapshot>,
        direction: Direction,
        paths: Vec<PathBuf>,
        displayed: Option<&ComparisonResult>,
        c: &Cancel,
    ) -> Result<Self> {
        validate(&s, c)?;
        let files = s
            .status
            .as_ref()
            .and_then(|v| v.files.as_ref())
            .ok_or(Failure::Unsupported)?;
        let mut unique = std::collections::BTreeSet::new();
        let mut expected = vec![];
        for path in paths {
            let row = &files[files
                .binary_search_by(|f| f.path.cmp(&path))
                .map_err(|_| Failure::Stale)?];
            if row.submodule.is_some() {
                return Err(Failure::Unsupported);
            }
            if direction == Direction::Stage {
                if matches!(
                    row.worktree,
                    Change::Ignored | Change::Conflict | Change::Clean
                ) {
                    return Err(Failure::Empty);
                }
            } else {
                if matches!(row.index, Change::Clean | Change::Conflict) {
                    return Err(Failure::Empty);
                }
                if row.index == Change::Renamed {
                    unique.insert(row.original.clone().ok_or(Failure::Unsupported)?);
                }
            }
            unique.insert(path);
        }
        let paths: Vec<_> = unique.into_iter().collect();
        if paths.is_empty() {
            return Err(Failure::Empty);
        }
        if direction == Direction::Stage {
            let mut size = 0;
            for p in &paths {
                c.check()?;
                let d = disk(&s.location, p, c)?;
                let row = &files[files
                    .binary_search_by(|v| v.path.cmp(p))
                    .map_err(|_| Failure::Stale)?];
                if (row.worktree == Change::Deleted) != (d.mode == 0) {
                    return Err(Failure::Stale);
                }
                if let Some(v) = displayed
                    && v.request.path == *p
                {
                    if v.request.generation != s.generation || v.request.identity != s.location.id {
                        return Err(Failure::Stale);
                    }
                    let m = &v.files[1];
                    if m.endpoint == Endpoint::Worktree
                        && (m.digest != Some(Sha256::digest(&d.bytes).into())
                            || m.mode.unwrap_or(0) != d.mode)
                    {
                        return Err(Failure::Stale);
                    }
                }
                size += d.bytes.len();
                if size > 64 * 1024 * 1024 {
                    return Err(Failure::Unsupported);
                }
                expected.push(d)
            }
        }
        Ok(Self {
            s,
            direction,
            paths,
            expected,
        })
    }
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
    pub fn execute(self, c: &Cancel) -> Receipt {
        transact(&self.s, c, |r, lock| {
            let b = Backend::new(&self.s, c)?;
            let git = r.inner.to_thread_local();
            let mut changes = BTreeMap::new();
            let cfg = b.config()?;
            b.check_index_hooks(&cfg)?;
            let mut normalization = None;
            let mut added = Vec::new();
            match self.direction {
                Direction::Stage => {
                    let normalize = b.attributes(&self.paths, false, &cfg)?;
                    let index = git.index_or_empty().map_err(|_| Failure::Git)?;
                    for ((path, d), convert) in
                        self.paths.iter().zip(&self.expected).zip(&normalize)
                    {
                        c.check()?;
                        let name = backend::raw(path)?;
                        let entry = index.entry_by_path(name.as_slice().into());
                        if entry.is_none() {
                            added.push(name.clone());
                        }
                        let mut mode = d.mode;
                        if matches!(mode, 0o100644 | 0o100755)
                            && cfg
                                .get("core.filemode")
                                .is_some_and(|v| matches!(v.as_str(), "false" | "0" | "off" | "no"))
                        {
                            mode = entry.map_or(0o100644, |e| {
                                if e.mode.bits() == 0o100755 {
                                    0o100755
                                } else {
                                    0o100644
                                }
                            })
                        }
                        let value = if mode == 0 {
                            None
                        } else {
                            let mut bytes = d.bytes.clone();
                            if *convert && mode != 0o120000 {
                                if bytes.contains(&0)
                                    || cfg.get("core.safecrlf").is_some_and(|v| {
                                        !matches!(
                                            v.to_ascii_lowercase().as_str(),
                                            "false" | "off" | "no" | "0"
                                        )
                                    })
                                {
                                    return Err(Failure::Conversion);
                                }
                                let mut i = 0;
                                bytes.retain(|_| {
                                    i += 1;
                                    d.bytes[i - 1] != 13 || d.bytes.get(i) != Some(&10)
                                });
                            }
                            let oid = git.write_blob(&bytes).map_err(|_| Failure::Git)?;
                            Some((mode, oid.to_string()))
                        };
                        changes.insert(name, value);
                    }
                    normalization = Some(normalize);
                    if !added.is_empty() {
                        let untracked =
                            b.run(&["ls-files", "--others", "--exclude-standard", "-z"], &[])?;
                        let allowed: HashSet<_> = untracked.split(|b| *b == 0).collect();
                        if added.iter().any(|n| !allowed.contains(n.as_slice())) {
                            return Err(Failure::Stale);
                        }
                    }
                }
                Direction::Unstage => {
                    let tree = if self.s.metadata.head.commit().is_some() {
                        Some(git.head_tree().map_err(|_| Failure::Git)?)
                    } else {
                        None
                    };
                    // A tree lookup scans a directory linearly. Share that scan across siblings.
                    for group in self.paths.chunk_by(|x, y| x.parent() == y.parent()) {
                        c.check()?;
                        let parent = group[0].parent().ok_or(Failure::Unsupported)?;
                        let nested;
                        let directory = match &tree {
                            Some(root) if !parent.as_os_str().is_empty() => {
                                nested = match root
                                    .lookup_entry_by_path(parent)
                                    .map_err(|_| Failure::Git)?
                                {
                                    Some(entry) => Some(
                                        entry
                                            .object()
                                            .map_err(|_| Failure::Git)?
                                            .try_into_tree()
                                            .map_err(|_| Failure::Unsupported)?,
                                    ),
                                    None => None,
                                };
                                nested.as_ref()
                            }
                            other => other.as_ref(),
                        };
                        let mut entries = BTreeMap::new();
                        if let Some(t) = directory {
                            for entry in t.iter() {
                                let e = entry.map_err(|_| Failure::Git)?;
                                let key = e.filename().to_vec();
                                if group
                                    .binary_search_by(|p| {
                                        p.file_name()
                                            .map(|n| n.as_encoded_bytes())
                                            .cmp(&Some(key.as_slice()))
                                    })
                                    .is_ok()
                                {
                                    entries.insert(
                                        key,
                                        (u32::from(e.mode().value()), e.object_id().to_string()),
                                    );
                                }
                            }
                        }
                        for p in group {
                            let value = entries.remove(
                                p.file_name()
                                    .ok_or(Failure::Unsupported)?
                                    .as_encoded_bytes(),
                            );
                            if value.as_ref().is_some_and(|(mode, _)| *mode == 0o40000) {
                                return Err(Failure::Unsupported);
                            }
                            changes.insert(backend::raw(p)?, value);
                        }
                    }
                }
            }
            let bytes = updated(&b, changes, git.object_hash())?;
            lock.publish(&self.s, c, &bytes, || {
                let final_cfg = b.config()?;
                b.check_index_hooks(&final_cfg)?;
                if let Some(rules) = normalization
                    && (cfg != final_cfg || b.attributes(&self.paths, false, &final_cfg)? != rules)
                {
                    return Err(Failure::Stale);
                }
                for (p, d) in self.paths.iter().zip(&self.expected) {
                    if disk(&self.s.location, p, c)? != *d {
                        return Err(Failure::Stale);
                    }
                }
                Ok(())
            })?;
            Ok(Effect::Index)
        })
    }
}
type Entries = BTreeMap<Vec<u8>, Option<(u32, String)>>;
pub(super) fn updated(b: &Backend, changes: Entries, hash: gix::hash::Kind) -> Result<Vec<u8>> {
    let list = || -> Result<BTreeMap<Vec<u8>, Vec<u8>>> {
        let data = b.run(&["ls-files", "--stage", "-z"], &[])?;
        let mut map = BTreeMap::new();
        for row in data.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let pos = row
                .iter()
                .position(|b| *b == 9)
                .ok_or(Failure::Unsupported)?;
            if !row[..pos].ends_with(b" 0") {
                return Err(Failure::Operation);
            }
            map.insert(row[pos + 1..].to_vec(), row[..pos].to_vec());
        }
        Ok(map)
    };
    let mut expected = list()?;
    let mut changed = false;
    let mut input = vec![];
    let null = "0".repeat(hash.len_in_hex());
    for (path, entry) in changes {
        if let Some((mode, oid)) = entry {
            let header = format!("{mode:o} {oid} 0");
            input.extend(header.as_bytes());
            let header = header.into_bytes();
            changed |= expected.get(&path) != Some(&header);
            expected.insert(path.clone(), header);
        } else {
            input.extend(format!("0 {null}").as_bytes());
            changed |= expected.remove(&path).is_some();
        }
        input.push(9);
        input.extend(path);
        input.push(0);
    }
    if !changed {
        return Err(Failure::Empty);
    }
    b.run(&["update-index", "-z", "--index-info"], &input)?;
    if list()? != expected {
        return Err(Failure::Stale);
    }
    Ok(fs::read(&b.index)?)
}
