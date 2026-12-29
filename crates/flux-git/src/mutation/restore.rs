//! One previous image per worktree, published before any file replacement.
use super::*;
use crate::diff::{self, Body, Comparison, Request};
use index::Disk;
use rustix::fs::{AtFlags, Mode, OFlags, RenameFlags, open, openat, renameat_with, unlinkat};
use std::os::unix::{
    ffi::{OsStrExt, OsStringExt},
    fs::{DirBuilderExt, MetadataExt, PermissionsExt},
};

fn ioerr(e: rustix::io::Errno) -> Failure {
    io::Error::from(e).into()
}
fn slot(root: &Path, s: &Snapshot) -> PathBuf {
    let mut h = Sha256::new();
    h.update(s.location.root.as_os_str().as_bytes());
    h.update([0]);
    h.update(s.location.git_dir.as_os_str().as_bytes());
    let mut key = String::new();
    for byte in h.finalize() {
        use std::fmt::Write;
        let _ = write!(key, "{byte:02x}");
    }
    root.join(key)
}
fn original(s: &Snapshot, p: &Path, c: &Cancel) -> Result<Disk> {
    let d = index::disk(&s.location, p, c)?;
    if d.mode == 0 {
        return Ok(d);
    }
    if !matches!(d.mode, 0o100644 | 0o100755) {
        return Err(Failure::Unsupported);
    }
    let m = s.location.root.join(p).symlink_metadata()?;
    if !m.is_file() || m.nlink() != 1 || m.mode() & 0o7000 != 0 || m.mode() & 0o400 == 0 {
        return Err(Failure::Unsupported);
    }
    Ok(Disk {
        mode: m.mode() & 0o777,
        bytes: d.bytes,
    })
}
fn backup(s: &Snapshot, path: &Path, previous: &Disk, after: &Disk) -> Result<Vec<u8>> {
    let mut record = vec![];
    record.extend(previous.mode.to_le_bytes());
    record.extend(after.mode.to_le_bytes());
    record.extend(Sha256::digest(&after.bytes));
    let name = path.as_os_str().as_bytes();
    if name.len() > 4096 {
        return Err(Failure::Unsupported);
    }
    record.extend(s.index_stamp.ok_or(Failure::Recovery)?);
    record.extend((name.len() as u32).to_le_bytes());
    record.extend(name);
    record.extend(&previous.bytes);
    record.extend(Sha256::digest(&record));
    Ok(record)
}
fn store(root: &Path, dest: &Path, data: &[u8]) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)?;
    if !root.symlink_metadata()?.is_dir() || root.metadata()?.mode() & 0o077 != 0 {
        return Err(Failure::Recovery);
    }
    crate::repository::owned(root)?;
    let dir = File::open(root)?;
    dir.try_lock().map_err(|_| Failure::Recovery)?;
    if dest.try_exists()? {
        load(dest)?;
    }
    if !dest.try_exists()? && fs::read_dir(root)?.take(8).count() == 8 {
        return Err(Failure::Recovery);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dest).map_err(|_| Failure::Recovery)?;
    dir.sync_all()?;
    Ok(())
}
fn load(file: &Path) -> Result<Vec<u8>> {
    let parent = file.parent().ok_or(Failure::Recovery)?;
    let meta = parent.symlink_metadata().map_err(|_| Failure::Recovery)?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err(Failure::Recovery);
    }
    crate::repository::owned(parent).map_err(|_| Failure::Recovery)?;
    crate::repository::owned(file).map_err(|_| Failure::Recovery)?;
    let f = File::from(
        open(
            file,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(|_| Failure::Recovery)?,
    );
    let m = f.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.mode() & 0o077 != 0
        || m.len() > diff::MAX_BYTES as u64 + 4200
    {
        return Err(Failure::Recovery);
    }
    let mut raw = vec![];
    f.take(m.len()).read_to_end(&mut raw)?;
    if raw.len() < 108 || Sha256::digest(&raw[..raw.len() - 32])[..] != raw[raw.len() - 32..] {
        return Err(Failure::Recovery);
    }
    Ok(raw)
}
pub struct Restoration {
    s: Arc<Snapshot>,
    root: PathBuf,
    path: PathBuf,
    before: Disk,
    after: Disk,
    recover: Option<Vec<u8>>,
}
impl Restoration {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn prepare(
        s: Arc<Snapshot>,
        shown: &diff::ComparisonResult,
        root: PathBuf,
        c: &Cancel,
    ) -> Result<Self> {
        let r = validate(&s, c)?;
        let path = shown.request.path.clone();
        if shown.request.identity != s.location.id
            || shown.request.generation != s.generation
            || shown.request.comparison != Comparison::Unstaged
            || shown.request.ignore_space
        {
            return Err(Failure::Selection);
        }
        let d = r.compare(
            &s,
            Request::new(&s, path.clone(), Comparison::Unstaged, false),
            c,
        )?;
        let (Body::Text(t), Body::Text(old)) = (&d.body, &shown.body) else {
            return Err(Failure::Unsupported);
        };
        if (0..2).any(|i| {
            t.sources[i].text != old.sources[i].text || d.files[i].mode != shown.files[i].mode
        }) {
            return Err(Failure::Stale);
        }
        let mode = d.files[0].mode.ok_or(Failure::Unsupported)?;
        if !matches!(mode, 0o100644 | 0o100755) || t.sources.iter().any(|v| v.lfs) {
            return Err(Failure::Unsupported);
        }
        Backend::new(&s, c)?.attrs(std::slice::from_ref(&path), true)?;
        let before = original(&s, &path, c)?;
        if before.bytes != t.sources[1].text.as_bytes()
            || d.files[1].mode.is_none() != (before.mode == 0)
        {
            return Err(Failure::Stale);
        }
        let perms = if before.mode == 0 { 0o600 } else { before.mode };
        let after = Disk {
            mode: if mode == 0o100755 {
                perms | 0o100
            } else {
                perms & !0o111
            },
            bytes: t.sources[0].text.as_bytes().to_vec(),
        };
        if after == before {
            return Err(Failure::Empty);
        }
        Ok(Self {
            s,
            root,
            path,
            before,
            after,
            recover: None,
        })
    }
    pub fn recovery(s: Arc<Snapshot>, root: PathBuf, c: &Cancel) -> Result<Self> {
        let raw = load(&slot(&root, &s))?;
        let int = |i: usize| u32::from_le_bytes([raw[i], raw[i + 1], raw[i + 2], raw[i + 3]]);
        if raw[40..72] != s.index_stamp.ok_or(Failure::Stale)? {
            return Err(Failure::Stale);
        }
        let n = int(72) as usize;
        if n > 4096 || n + 108 > raw.len() || int(0) > 0o777 {
            return Err(Failure::Recovery);
        }
        let path = PathBuf::from(std::ffi::OsString::from_vec(raw[76..76 + n].to_vec()));
        let r = validate(&s, c)?;
        let git = r.inner.to_thread_local();
        let index = git.index_or_empty().map_err(|_| Failure::Git)?;
        let name = backend::raw(&path)?;
        if !index
            .entry_by_path(name.as_slice().into())
            .is_some_and(|e| matches!(e.mode.bits(), 0o100644 | 0o100755))
        {
            return Err(Failure::Recovery);
        }
        let before = original(&s, &path, c)?;
        if int(4) != before.mode || Sha256::digest(&before.bytes)[..] != raw[8..40] {
            return Err(Failure::Stale);
        }
        let after = Disk {
            mode: int(0),
            bytes: raw[76 + n..raw.len() - 32].to_vec(),
        };
        Ok(Self {
            s,
            root,
            path,
            before,
            after,
            recover: Some(raw),
        })
    }
    pub fn execute(self, c: &Cancel) -> Receipt {
        transact(&self.s, c, |_, lock| {
            let dest = slot(&self.root, &self.s);
            let verify = || -> Result<()> {
                validate(&self.s, c)?;
                if !lock.matches() {
                    return Err(Failure::IndexLock);
                }
                if original(&self.s, &self.path, c)? != self.before {
                    return Err(Failure::Stale);
                }
                Ok(())
            };
            verify()?;
            if let Some(data) = &self.recover {
                if load(&dest)? != *data {
                    return Err(Failure::Stale);
                }
            } else {
                Backend::new(&self.s, c)?.attrs(std::slice::from_ref(&self.path), true)?;
                let data = backup(&self.s, &self.path, &self.before, &self.after)?;
                store(&self.root, &dest, &data).map_err(|_| Failure::Recovery)?;
            }
            self.replace(verify)?;
            if self.recover.is_some() {
                if load(&dest).ok().as_ref() != self.recover.as_ref() {
                    return Err(Failure::Partial);
                }
                fs::remove_file(dest).map_err(|_| Failure::Partial)?;
                Ok(Effect::Recovered)
            } else {
                Ok(Effect::Restored)
            }
        })
    }
    fn replace(&self, verify: impl Fn() -> Result<()>) -> Result<()> {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let mut dir = open(&self.s.location.root, flags, Mode::empty()).map_err(ioerr)?;
        let mut parts = self.path.components();
        let name = parts.next_back().ok_or(Failure::Unsupported)?.as_os_str();
        for part in parts {
            dir = openat(&dir, part.as_os_str(), flags, Mode::empty()).map_err(ioerr)?
        }
        let dir = File::from(dir);
        let pinned = dir.metadata()?;
        let verify = || -> Result<()> {
            verify()?;
            let parent = self
                .s
                .location
                .root
                .join(&self.path)
                .parent()
                .ok_or(Failure::Stale)?
                .metadata()?;
            if parent.dev() != pinned.dev() || parent.ino() != pinned.ino() {
                return Err(Failure::Stale);
            }
            Ok(())
        };
        let temp = format!(
            ".flux-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(|_| Failure::Git)?
                .as_nanos()
        );
        let remove = || unlinkat(&dir, &temp, AtFlags::empty()).map_err(|_| Failure::Partial);
        if self.after.mode == 0 {
            verify()?;
            renameat_with(&dir, name, &dir, &temp, RenameFlags::NOREPLACE).map_err(ioerr)?;
        } else {
            let mut f = File::from(
                openat(
                    &dir,
                    &temp,
                    OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
                    Mode::from_bits_retain(0o600),
                )
                .map_err(ioerr)?,
            );
            let publish = || -> Result<()> {
                f.write_all(&self.after.bytes)?;
                f.set_permissions(fs::Permissions::from_mode(self.after.mode))?;
                f.sync_all()?;
                verify()?;
                let how = if self.before.mode == 0 {
                    RenameFlags::NOREPLACE
                } else {
                    RenameFlags::EXCHANGE
                };
                renameat_with(&dir, &temp, &dir, name, how).map_err(ioerr)?;
                Ok(())
            };
            let mut publish = publish;
            if let Err(e) = publish() {
                remove()?;
                return Err(e);
            }
        }
        // Never unlink a displaced file unless it still matches the reviewed source.
        if self.before.mode != 0 {
            let displaced = self.path.with_file_name(&temp);
            if original(&self.s, &displaced, &Cancel::default()).ok()
                != Some(Disk {
                    mode: self.before.mode,
                    bytes: self.before.bytes.clone(),
                })
            {
                return Err(Failure::Partial);
            }
            remove()?;
        }
        if original(&self.s, &self.path, &Cancel::default())
            .ok()
            .as_ref()
            != Some(&self.after)
        {
            return Err(Failure::Unknown);
        }
        Ok(())
    }
}

pub(super) fn save_conflict(
    s: Arc<Snapshot>,
    path: PathBuf,
    root: PathBuf,
    expected: &Disk,
    result: &Disk,
    verify: impl Fn() -> Result<()>,
) -> Result<()> {
    let before = original(&s, &path, &Cancel::default())?;
    if before.bytes != expected.bytes
        || (before.mode == 0) != (expected.mode == 0)
        || (result.mode != 0 && expected.mode != 0 && result.mode != expected.mode)
    {
        return Err(Failure::Stale);
    }
    let after = Disk {
        mode: if result.mode == 0 {
            0
        } else if before.mode == 0 {
            if result.mode == 0o100755 {
                0o700
            } else {
                0o600
            }
        } else {
            before.mode
        },
        bytes: result.bytes.clone(),
    };
    let data = backup(&s, &path, &before, &after)?;
    let dest = slot(&root, &s);
    verify()?;
    store(&root, &dest, &data).map_err(|_| Failure::Recovery)?;
    let job = Restoration {
        s,
        path,
        root,
        before,
        after,
        recover: None,
    };
    job.replace(|| {
        verify()?;
        if original(&job.s, &job.path, &Cancel::default())? != job.before {
            return Err(Failure::Stale);
        }
        Ok(())
    })
}
