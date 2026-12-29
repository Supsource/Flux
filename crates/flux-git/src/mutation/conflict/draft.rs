//! Profile-only, explicit resolution checkpoints. The selected file is never written here.
use super::*;
#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    version: u8,
    key: String,
    identity: Vec<u8>,
    revision: u64,
    pub updated: u64,
    pub text: String,
}
impl Draft {
    pub fn revision(&self) -> u64 {
        self.revision
    }
}
impl Document {
    fn draft_key(&self) -> String {
        let mut h = Sha256::new();
        let l = &self.workspace.snap.location;
        for p in [&l.common_dir, &l.git_dir, &l.root, &self.path] {
            h.update(p.as_os_str().as_encoded_bytes());
            h.update([0])
        }
        h.finalize().iter().map(|v| format!("{v:02x}")).collect()
    }
    fn identity(&self) -> Vec<u8> {
        let mut h = Sha256::new();
        h.update(self.draft_key());
        for entry in &self.workspace.state.0 {
            h.update([entry.is_some() as u8]);
            if let Some(id) = entry {
                h.update(id)
            }
        }
        if let Some(head) = self.workspace.snap.metadata.head.commit() {
            h.update(head.id.0.as_bytes())
        }
        for v in &self.workspace.files[&self.path].0 {
            h.update([v.is_some() as u8]);
            if let Some(s) = v {
                h.update(s.mode.to_le_bytes());
                h.update(s.id.as_bytes())
            }
        }
        h.update(self.disk.mode.to_le_bytes());
        h.update(&self.disk.bytes);
        h.finalize().to_vec()
    }
    pub fn read_draft(&self, dir: &Path) -> Result<Option<(Draft, bool)>> {
        let key = self.draft_key();
        if dir.try_exists()? && !fs::symlink_metadata(dir)?.is_dir() {
            return Err(Failure::Recovery);
        }
        let p = dir.join(&key);
        if !p.try_exists()? {
            return Ok(None);
        }
        let m = fs::symlink_metadata(&p)?;
        if !m.is_file() || m.len() > 512 * 1024 {
            return Err(Failure::Recovery);
        }
        let mut data = vec![];
        File::open(p)?.take(512 * 1024 + 1).read_to_end(&mut data)?;
        let draft: Draft = serde_json::from_slice(&data).map_err(|_| Failure::Recovery)?;
        if draft.version != 1
            || draft.revision == 0
            || draft.key != key
            || !supported(draft.text.as_bytes())
        {
            return Err(Failure::Recovery);
        }
        let matches = draft.identity == self.identity();
        Ok(Some((draft, matches)))
    }
    pub fn write_draft(&self, dir: &Path, expected: u64, content: Option<String>) -> Result<()> {
        let _lease = Lease::take(&self.workspace.snap.location)?;
        let old = self.read_draft(dir)?;
        if old.as_ref().map_or(0, |(v, _)| v.revision) != expected {
            return Err(Failure::Stale);
        }
        let key = self.draft_key();
        let path = dir.join(&key);
        let Some(text) = content else {
            if expected > 0 {
                fs::remove_file(path)?
            }
            return Ok(());
        };
        if !self.editable || !supported(text.as_bytes()) || old.is_some_and(|(_, ok)| !ok) {
            return Err(Failure::Stale);
        }
        let revision = expected.checked_add(1).ok_or(Failure::Recovery)?;
        let draft = Draft {
            version: 1,
            key,
            identity: self.identity(),
            revision,
            updated: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(|_| Failure::Recovery)?
                .as_secs(),
            text,
        };
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        if !fs::symlink_metadata(dir)?.is_dir()
            || expected == 0 && fs::read_dir(dir)?.take(32).count() == 32
        {
            return Err(Failure::Recovery);
        }
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut f, &draft).map_err(|_| Failure::Recovery)?;
        f.as_file().sync_all()?;
        f.persist(path).map_err(|_| Failure::Recovery)?;
        #[cfg(unix)]
        File::open(dir)?.sync_all()?;
        Ok(())
    }
}
