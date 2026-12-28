use super::*;
use crate::FileStatus;
use std::{
    fs::{self, File},
    io::Read,
    path::{Component, Path},
};

pub(crate) fn validate(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || path.components().any(|v| {
            !matches!(v, Component::Normal(_)) || v.as_os_str().eq_ignore_ascii_case(".git")
        })
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

/// Validate before passing a regular file to an explicit OS action.
pub fn working_file(root: &Path, path: &Path) -> Result<PathBuf> {
    let p = checked_path(root, path)?;
    if !p.is_file() {
        return Err(Error::Unsupported);
    }
    Ok(p)
}
fn checked_path(root: &Path, path: &Path) -> Result<PathBuf> {
    validate(path)?;
    let mut p = root.to_owned();
    for part in path.components() {
        p.push(part);
        let m = fs::symlink_metadata(&p)?;
        if m.is_symlink() {
            return Err(Error::Unsupported);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return Err(Error::Unsupported);
            }
        }
    }
    if !p.canonicalize()?.starts_with(root) {
        return Err(Error::Unsupported);
    }
    Ok(p)
}

pub(super) fn load(
    repo: &gix::Repository,
    index: &gix::index::State,
    m: &mut Metadata,
    file: &FileStatus,
    c: &Cancel,
) -> Result<Option<Vec<u8>>> {
    c.check()?;
    validate(&m.path)?;
    let entry = match m.endpoint {
        Endpoint::Commit => return Err(Error::Invalid),
        Endpoint::Head if repo.head()?.is_unborn() => None,
        Endpoint::Head => repo
            .head_tree()?
            .lookup_entry_by_path(&m.path)?
            .map(|e| (e.object_id(), u32::from(e.mode().value()))),
        Endpoint::Index => {
            let path =
                gix::path::to_unix_separators_on_windows(gix::path::into_bstr(m.path.as_path())?);
            index
                .entry_by_path(&path)
                .filter(|e| !e.flags.contains(gix::index::entry::Flags::INTENT_TO_ADD))
                .map(|e| (e.id, e.mode.bits()))
        }
        Endpoint::Worktree => {
            if file.worktree == Change::Deleted
                || (file.index == Change::Deleted && file.worktree == Change::Clean)
            {
                return Ok(Some(vec![]));
            }
            let root = repo.workdir().ok_or(Error::Unsupported)?;
            if file.submodule.is_some() {
                m.mode = Some(0o160000);
                m.id = file.submodule_head.clone();
                return Ok(None);
            }
            if file.worktree == Change::Clean {
                let path = gix::path::to_unix_separators_on_windows(gix::path::into_bstr(
                    m.path.as_path(),
                )?);
                if let Some(e) = index.entry_by_path(&path)
                    && e.mode.bits() == 0o160000
                {
                    m.mode = Some(0o160000);
                    m.id = Some(ObjectId(e.id.to_string()));
                    return Ok(None);
                }
            }
            return worktree(root, m, c).map(Some);
        }
    };
    let Some((id, mode)) = entry else {
        return Ok(Some(vec![]));
    };
    m.mode = Some(mode);
    m.id = Some(ObjectId(id.to_string()));
    if mode == 0o160000 {
        return Ok(None);
    }
    let Ok(header) = repo.find_header(id) else {
        return Ok(None);
    };
    m.size = Some(header.size());
    if header.size() > MAX_BYTES as u64 || header.kind() != gix::object::Kind::Blob {
        return Ok(None);
    }
    c.check()?;
    Ok(Some(repo.find_blob(id)?.take_data()))
}

pub(crate) fn worktree(root: &Path, m: &mut Metadata, c: &Cancel) -> Result<Vec<u8>> {
    #[cfg(unix)]
    let file = {
        use rustix::fs::{AtFlags, FileType, Mode, OFlags, open, openat, readlinkat, statat};
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let dir = flags | OFlags::DIRECTORY;
        let err = |e: rustix::io::Errno| Error::from(std::io::Error::from(e));
        let mut fd = open(root, dir, Mode::empty()).map_err(err)?;
        let mut parts = m.path.components();
        let name = parts.next_back().ok_or(Error::Invalid)?.as_os_str();
        for part in parts {
            c.check()?;
            fd = openat(&fd, part.as_os_str(), dir, Mode::empty()).map_err(err)?;
        }
        let st = statat(&fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(err)?;
        match FileType::from_raw_mode(st.st_mode) {
            FileType::Symlink => {
                let data = readlinkat(&fd, name, Vec::new()).map_err(err)?.into_bytes();
                m.mode = Some(0o120000);
                m.size = Some(data.len() as u64);
                return Ok(data);
            }
            FileType::RegularFile => (),
            _ => return Err(Error::Unsupported),
        }
        m.mode = Some(if st.st_mode & 0o100 != 0 {
            0o100755
        } else {
            0o100644
        });
        File::from(openat(&fd, name, flags, Mode::empty()).map_err(err)?)
    };
    #[cfg(not(unix))]
    let file = {
        m.mode = Some(0o100644);
        File::open(working_file(root, &m.path)?)?
    };
    let before = file.metadata()?;
    if !before.is_file() {
        return Err(Error::Unsupported);
    }
    m.size = Some(before.len());
    if before.len() > MAX_BYTES as u64 {
        return Ok(vec![]);
    }
    let mut out = Vec::with_capacity(before.len() as usize);
    let mut buf = [0; 32768];
    let mut reader = &file;
    loop {
        c.check()?;
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if out.len() + n > MAX_BYTES {
            return Err(Error::Changed);
        }
        out.extend_from_slice(&buf[..n])
    }
    if out.len() as u64 != before.len()
        || before.modified().ok() != file.metadata()?.modified().ok()
    {
        return Err(Error::Changed);
    }
    Ok(out)
}
