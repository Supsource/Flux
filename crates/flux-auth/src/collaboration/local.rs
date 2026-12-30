use super::*;
use std::io::Read;
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    account: u64,
    repository: u64,
    pub revision: u64,
    pub updated: u64,
    pub draft: Option<Draft>,
    pub recent: Vec<Topic>,
}
const LIMIT: usize = 1024 * 1024;
impl Archive {
    pub(super) fn read(path: &Path, p: &Project) -> Result<Self> {
        if !path.try_exists().map_err(metadata)? {
            return Ok(Self {
                account: p.account,
                repository: p.repository,
                ..Default::default()
            });
        }
        if !path.symlink_metadata().map_err(metadata)?.is_file() {
            return Err(Error::Metadata);
        }
        let mut data = vec![];
        std::fs::File::open(path)
            .map_err(metadata)?
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut data)
            .map_err(metadata)?;
        if data.len() > LIMIT {
            return Err(Error::Metadata);
        }
        let state: Self = decode(&data).map_err(metadata)?;
        if state.account != p.account
            || state.repository != p.repository
            || state.recent.len() > 12
            || state
                .recent
                .iter()
                .any(|t| t.key.repository != p.repository)
        {
            return Err(Error::Metadata);
        }
        if let Some(d) = &state.draft {
            d.validate(p)?
        }
        Ok(state)
    }
    fn store(&mut self, path: &Path) -> Result<()> {
        let data = loop {
            let bytes = serde_json::to_vec(self).map_err(metadata)?;
            if bytes.len() <= LIMIT {
                break bytes;
            }
            self.recent.pop().ok_or(Error::Metadata)?;
        };
        let mut f = tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Metadata)?)
            .map_err(metadata)?;
        f.write_all(&data).map_err(metadata)?;
        f.as_file().sync_all().map_err(metadata)?;
        f.persist(path).map_err(metadata)?;
        Ok(())
    }
    pub(super) fn update(
        path: &Path,
        p: &Project,
        revision: u64,
        draft: Option<Draft>,
    ) -> Result<Screen> {
        let mut a = Self::read(path, p)?;
        if revision != a.revision
            || matches!((&a.draft,&draft),(Some(old),Some(new))if old.target!=new.target||old.op!=new.op||old.kind!=new.kind)
        {
            return Err(Error::Changed);
        }
        a.revision = revision.checked_add(1).ok_or(Error::Metadata)?;
        a.updated = now()?;
        a.draft = draft;
        a.store(path)?;
        Ok(Screen::Local(Box::new(a)))
    }
    pub(super) fn clear_recent(path: &Path, p: &Project) -> Result<Screen> {
        let mut a = Self::read(path, p)?;
        a.recent.clear();
        a.store(path)?;
        Ok(Screen::Local(Box::new(a)))
    }
    pub(super) fn remember(path: &Path, p: &Project, t: &Topic) -> Result<()> {
        let mut a = Self::read(path, p)?;
        a.recent.retain(|v| v.key.node != t.key.node);
        let mut t = t.clone();
        t.partial = true;
        t.comments.clear();
        a.recent.insert(0, t);
        a.recent.truncate(12);
        a.store(path)
    }
}
