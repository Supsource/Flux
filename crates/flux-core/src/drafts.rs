//! Local messages only. Never include these values in diagnostics.
use crate::Storage;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::Path,
};

const MAX: u64 = 4 * 1024 * 1024;
const FILE: &str = "commit-drafts-v1.json";
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drafts {
    messages: BTreeMap<String, (String, String)>,
}
fn key(git_dir: &Path) -> String {
    let hash = Sha256::digest(git_dir.as_os_str().as_encoded_bytes());
    let mut s = String::new();
    for b in hash {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}
impl Drafts {
    pub fn get(&self, dir: &Path) -> Option<&(String, String)> {
        self.messages.get(&key(dir))
    }
    pub fn set(&mut self, dir: &Path, subject: &str, body: &str) {
        if subject.is_empty() && body.is_empty() {
            self.messages.remove(&key(dir));
        } else {
            self.messages
                .insert(key(dir), (subject.into(), body.into()));
        }
    }
}
impl Storage {
    /// Held from before the first read until the event loop and shutdown saves finish.
    pub fn lock_profile(&self) -> io::Result<fs::File> {
        fs::create_dir_all(&self.data)?;
        let path = self.data.join("profile.lock");
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        lock.try_lock()?;
        Ok(lock)
    }
    pub fn load_drafts(&self) -> io::Result<Drafts> {
        let path = self.data.join(FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Drafts::default()),
            Err(e) => return Err(e),
            Ok(m) => {
                if !m.is_file() || m.len() > MAX {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if m.mode() & 0o077 != 0 || m.nlink() != 1 {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                }
            }
        }
        let mut bytes = vec![];
        fs::File::open(path)?
            .take(MAX + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data: Drafts =
            serde_json::from_slice(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        if data.messages.iter().any(|(k, (s, b))| {
            k.len() != 64
                || !k.bytes().all(|v| v.is_ascii_hexdigit())
                || s.contains(['\0', '\r', '\n'])
                || b.contains('\0')
        }) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(data)
    }
    pub fn save_drafts(&self, data: &Drafts) -> io::Result<()> {
        let bytes = serde_json::to_vec(data).map_err(|_| io::ErrorKind::InvalidData)?;
        if bytes.len() as u64 > MAX {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.data)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.data.join(FILE))?;
        #[cfg(unix)]
        fs::File::open(&self.data)?.sync_all()?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_restart_and_lock() -> io::Result<()> {
        let t = tempfile::tempdir()?;
        let storage = || Storage {
            config: t.path().into(),
            data: t.path().into(),
        };
        let lease = storage().lock_profile()?;
        let mut registry = storage().load_registry()?;
        registry.no_drafts = true;
        storage().save_registry(&registry)?;
        assert!(storage().lock_profile().is_err());
        assert!(storage().load_registry()?.no_drafts);
        let mut d = storage().load_drafts()?;
        let a = Path::new("main/.git");
        let b = Path::new("main/.git/worktrees/other");
        d.set(a, "first", "a\nb");
        d.set(b, "other", "é");
        storage().save_drafts(&d)?;
        drop(lease);
        let _second = storage().lock_profile()?;
        let mut d = storage().load_drafts()?;
        assert_eq!(d.get(a).unwrap().1, "a\nb");
        assert_eq!(d.get(b).unwrap().0, "other");
        d.set(a, "", "");
        storage().save_drafts(&d)?;
        assert!(storage().load_drafts()?.get(a).is_none());
        d.set(a, "large", &"x".repeat(MAX as usize));
        assert!(storage().save_drafts(&d).is_err());
        assert_eq!(storage().load_drafts()?.get(b).unwrap().1, "é");
        fs::write(t.path().join(FILE), b"{")?;
        assert!(storage().load_drafts().is_err());
        Ok(())
    }
}
