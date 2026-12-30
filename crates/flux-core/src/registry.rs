//! Local organization and last session. No repository inspection occurs here.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    ffi::OsString,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub type Id = u64;
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Entry {
    #[serde(default)]
    pub family: Option<OsString>,
    #[serde(default)]
    pub github: Option<u64>,
    #[serde(default)]
    pub hosted: BTreeMap<String, (u64, u64)>,
    #[serde(default)]
    pub remote_accounts: BTreeMap<String, u64>,
    pub root: OsString,
    pub identity: OsString,
    pub alias: String,
    pub group: String,
    pub favorite: bool,
    pub added: u64,
    pub opened: u64,
}
impl Entry {
    pub fn name(&self) -> String {
        if !self.alias.is_empty() {
            return self.alias.clone();
        }
        Path::new(&self.root)
            .file_name()
            .unwrap_or(&self.root)
            .to_string_lossy()
            .into_owned()
    }
}
#[derive(Default, Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Recent,
    Name,
    Added,
    Favorites,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Registry {
    #[serde(default)]
    pub family_only: bool,
    #[serde(default)]
    pub open_created_worktree: bool,
    #[serde(default)]
    pub review: ReviewPreferences,
    last: Id,
    pub entries: BTreeMap<Id, Entry>,
    pub tabs: Vec<Id>,
    pub active: Option<Id>,
    pub groups: Vec<String>,
    pub sort: Sort,
    pub no_restore: bool,
    #[serde(default)]
    pub no_drafts: bool,
    pub collapsed: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReviewPreferences {
    pub history_list: bool,
    pub inspector_width: u16,
    pub split: bool,
    pub spaces: bool,
    pub ignore: bool,
    pub wrap: bool,
    pub plain: bool,
    pub no_inline: bool,
    pub context_index: u8,
    pub font_index: u8,
}
impl ReviewPreferences {
    pub fn context(self) -> usize {
        [3, 6, 12, 0][self.context_index as usize % 4]
    }
    pub fn font(self) -> f32 {
        [12., 13., 14., 16., 11.][self.font_index as usize % 5]
    }
}
impl Registry {
    /// Register without changing tab order, active checkout or existing recency.
    pub fn register_worktree(&mut self, root: &Path, git: &Path, common: &Path) -> Option<Id> {
        if self
            .entries
            .values()
            .any(|e| e.root == root && e.identity != git)
        {
            return None;
        }
        let active = self.active;
        let existing = self
            .entries
            .iter()
            .find(|(_, e)| e.identity == git)
            .map(|(&id, e)| (id, e.opened));
        let open = existing.is_some_and(|(id, _)| self.tabs.contains(&id));
        let id = self.record(root, git, None)?;
        self.entries.get_mut(&id)?.family = Some(common.into());
        if !open {
            self.close(id)
        }
        self.active = active;
        if let Some((_, time)) = existing {
            self.entries.get_mut(&id)?.opened = time
        }
        Some(id)
    }

    pub fn record(&mut self, root: &Path, git: &Path, relocate: Option<Id>) -> Option<Id> {
        let mut matches = self
            .entries
            .iter()
            .filter(|(_, e)| e.identity == git || e.root == root)
            .map(|(&id, _)| id);
        let found = matches.next();
        if matches.next().is_some() {
            return None;
        }
        if let Some(id) = relocate
            && (!self.entries.contains_key(&id) || found.is_some_and(|v| v != id))
        {
            return None;
        }
        let now = now();
        let id = if let Some(id) = relocate.or(found) {
            id
        } else {
            self.last = self.last.checked_add(1)?;
            self.last
        };
        let e = self.entries.entry(id).or_insert_with(|| Entry {
            family: None,
            github: None,
            hosted: Default::default(),
            remote_accounts: BTreeMap::new(),
            root: root.into(),
            identity: git.into(),
            alias: String::new(),
            group: String::new(),
            favorite: false,
            added: now,
            opened: now,
        });
        e.family = None;
        e.root = root.into();
        e.identity = git.into();
        self.activate(id);
        Some(id)
    }
    pub fn activate(&mut self, id: Id) {
        if let Some(e) = self.entries.get_mut(&id) {
            e.opened = now();
            if !self.tabs.contains(&id) {
                self.tabs.push(id)
            }
            self.active = Some(id)
        }
    }
    pub fn close(&mut self, id: Id) {
        if let Some(i) = self.tabs.iter().position(|&v| v == id) {
            self.tabs.remove(i);
            if self.active == Some(id) {
                self.active = self.tabs.get(i).or(self.tabs.last()).copied()
            }
        }
    }
    pub fn remove(&mut self, id: Id) {
        self.close(id);
        self.entries.remove(&id);
    }
    pub fn group(&mut self, old: &str, new: &str) {
        let new = new.trim();
        if !old.is_empty() {
            self.groups.retain(|g| g != old);
            for e in self.entries.values_mut().filter(|e| e.group == old) {
                e.group = new.into()
            }
        }
        if !new.is_empty() && !self.groups.iter().any(|g| g == new) {
            self.groups.push(new.into())
        }
    }
    pub fn search(&self, q: &str, sort: Sort, quick: bool) -> Vec<Id> {
        let query = q.to_lowercase();
        let mut rows = Vec::new();
        for (&id, e) in &self.entries {
            if !quick && sort == Sort::Favorites && !e.favorite {
                continue;
            }
            let mut rank = 0;
            if !query.is_empty() {
                let hay =
                    format!("{} {} {}", e.name(), e.root.to_string_lossy(), e.group).to_lowercase();
                if !query.split_whitespace().all(|word| {
                    if hay.contains(word) {
                        true
                    } else {
                        rank = 1;
                        let mut chars = hay.chars();
                        quick && word.chars().all(|c| chars.any(|v| v == c))
                    }
                }) {
                    continue;
                }
            }
            rows.push((
                rank,
                quick && !e.favorite,
                if sort == Sort::Name {
                    e.name().to_lowercase()
                } else {
                    String::new()
                },
                std::cmp::Reverse(if sort == Sort::Added {
                    e.added
                } else {
                    e.opened
                }),
                std::cmp::Reverse(id),
            ));
        }
        rows.sort_unstable();
        rows.into_iter().map(|r| r.4.0).collect()
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64
}
impl Storage {
    pub fn load_registry(&self) -> io::Result<Registry> {
        read(&self.data.join("repositories-v1.json"))
    }
    pub fn save_registry(&self, r: &Registry) -> io::Result<()> {
        fs::create_dir_all(&self.data)?;
        let mut f = NamedTempFile::new_in(&self.data)?;
        let mut writer = io::BufWriter::new(&mut f);
        serde_json::to_writer(&mut writer, r)?;
        writer.flush()?;
        drop(writer);
        f.as_file().sync_all()?;
        f.persist(self.data.join("repositories-v1.json"))?;
        Ok(())
    }
}
pub fn read(path: &Path) -> io::Result<Registry> {
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Registry::default()),
        r => r?,
    };
    let mut r: Registry = serde_json::from_slice(&bytes)?;
    let mut roots = HashSet::new();
    let mut dirs = HashSet::new();
    let mut tabs = HashSet::new();
    let groups: HashSet<_> = r.groups.iter().collect();
    if r.last == u64::MAX
        || groups.len() != r.groups.len()
        || r.groups.iter().any(|g| g.trim().is_empty())
        || r.entries.iter().any(|(&id, e)| {
            id == 0
                || (!e.group.is_empty() && !groups.contains(&e.group))
                || id > r.last
                || !Path::new(&e.root).is_absolute()
                || !Path::new(&e.identity).is_absolute()
                || !roots.insert(&e.root)
                || !dirs.insert(&e.identity)
        })
        || r.tabs
            .iter()
            .any(|id| !r.entries.contains_key(id) || !tabs.insert(*id))
        || r.active.is_some_and(|id| !tabs.contains(&id))
        || r.active.is_none() != r.tabs.is_empty()
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if r.no_restore {
        r.tabs.clear();
        r.active = None
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistence_and_organization() {
        let d = tempfile::tempdir().unwrap();
        let s = Storage {
            config: d.path().into(),
            data: d.path().into(),
        };
        let mut r = s.load_registry().unwrap();
        let p = d.path();
        let a = r.record(p, &p.join(".git"), None).unwrap();
        assert_eq!(r.record(p, &p.join(".git"), None), Some(a));
        let b = r
            .record(&p.join("missing"), &p.join(".git/worktrees/b"), None)
            .unwrap();
        r.entries.get_mut(&a).unwrap().favorite = true;
        r.entries.get_mut(&a).unwrap().alias = "Atlas".into();
        r.group("", "Projects");
        r.entries.get_mut(&a).unwrap().group = "Projects".into();
        r.group("Projects", "Team");
        assert_eq!(r.search("team", Sort::Recent, false), [a]);
        assert_eq!(r.search("ats", Sort::Recent, true)[0], a);
        assert_eq!(r.search("", Sort::Favorites, false), [a]);
        assert_eq!(r.record(p, &p.join(".git"), Some(b)), None);
        r.tabs.swap(0, 1);
        s.save_registry(&r).unwrap();
        let mut r = s.load_registry().unwrap();
        assert_eq!(r.tabs, [b, a]);
        assert_eq!(r.active, Some(b));
        r.group("Team", "");
        assert!(r.entries[&a].group.is_empty());
        r.close(a);
        assert_eq!(r.active, Some(b));
        assert_eq!(
            r.record(&p.join("moved"), &p.join("moved/.git"), Some(b)),
            Some(b)
        );
        r.remove(b);
        assert_eq!(r.active, None);
        r.activate(a);
        r.no_restore = true;
        s.save_registry(&r).unwrap();
        assert!(s.load_registry().unwrap().tabs.is_empty());
        fs::write(p.join("repositories-v1.json"), "{").unwrap();
        assert!(s.load_registry().is_err());
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;
    #[test]
    fn sorting_removal_and_invalid_session() {
        let temp = tempfile::tempdir().unwrap();
        let p = temp.path();
        let mut r = Registry::default();
        let a = r.record(&p.join("Zulu"), &p.join("a"), None).unwrap();
        let b = r.record(&p.join("Alpha"), &p.join("b"), None).unwrap();
        assert_eq!(r.search("", Sort::Name, false), [b, a]);
        r.entries.get_mut(&a).unwrap().opened = 0;
        assert_eq!(r.search("", Sort::Recent, false), [b, a]);
        assert_eq!(r.record(&p.join("Alpha"), &p.join("a"), None), None);
        let f = p.join("db");
        r.tabs.push(a);
        fs::write(&f, serde_json::to_vec(&r).unwrap()).unwrap();
        assert!(read(&f).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn lossless_unix_paths() {
        use std::os::unix::ffi::OsStrExt;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(std::ffi::OsStr::from_bytes(b"n\xff"));
        let mut r = Registry::default();
        let id = r.record(&path, &path.join(".git"), None).unwrap();
        let f = temp.path().join("db");
        fs::write(&f, serde_json::to_vec(&r).unwrap()).unwrap();
        assert_eq!(read(&f).unwrap().entries[&id].root, path);
    }
}

#[test]
fn review_preferences_are_optional_and_round_trip() {
    let mut old = serde_json::to_value(Registry::default()).unwrap();
    old.as_object_mut().unwrap().remove("review");
    old.as_object_mut().unwrap().remove("no_drafts");
    let mut r: Registry = serde_json::from_value(old).unwrap();
    assert!(!r.no_drafts);
    r.no_drafts = true;
    assert_eq!(r.review.context(), 3);
    assert!(!r.review.ignore);
    r.review.split = true;
    r.review.font_index = 2;
    r.review.ignore = true;
    let next: Registry = serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap();
    assert!(next.review.split && next.review.ignore);
    assert_eq!(next.review.font(), 14.);
    assert!(next.no_drafts);
}

#[test]
fn account_links_upgrade_and_roundtrip() {
    let temp = tempfile::tempdir().unwrap();
    let mut r = Registry::default();
    let id = r
        .record(temp.path(), &temp.path().join(".git"), None)
        .unwrap();
    let e = r.entries.get_mut(&id).unwrap();
    let mut old = serde_json::to_value(&*e).unwrap();
    old.as_object_mut().unwrap().remove("hosted");
    old.as_object_mut().unwrap().remove("github");
    old.as_object_mut().unwrap().remove("remote_accounts");
    let legacy: Entry = serde_json::from_value(old).unwrap();
    assert!(legacy.github.is_none() && legacy.remote_accounts.is_empty());
    assert!(legacy.hosted.is_empty());
    e.hosted.insert("upstream".into(), (13, 71));
    e.github = Some(13);
    e.remote_accounts.insert("origin".into(), 42);
    let path = temp.path().join("library");
    std::fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
    let restored = read(&path).unwrap();
    assert_eq!(restored.entries[&id].hosted["upstream"], (13, 71));
    assert_eq!(restored.entries[&id].github, Some(13));
    assert_eq!(restored.entries[&id].remote_accounts["origin"], 42)
}

#[test]
fn registering_siblings_preserves_tabs() {
    let mut data = Registry::default();
    let p = Path::new("main");
    let id = data.record(p, &p.join(".git"), None).unwrap();
    let git = p.join(".git/worktrees/second");
    let sibling = data
        .register_worktree(Path::new("second"), &git, p)
        .unwrap();
    assert_eq!(
        data.register_worktree(Path::new("moved"), &git, p),
        Some(sibling)
    );
    assert_eq!(data.register_worktree(p, &git, p), None);
    assert_eq!(data.active, Some(id));
    assert_eq!(data.tabs, [id]);
}
#[test]
fn family_preferences_migrate_without_replacing_library() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = Storage::isolated(root.into());
    let mut r = Registry::default();
    let git = root.join(".git");
    let id = r.record(root, &git, None).unwrap();
    r.entries.get_mut(&id).unwrap().alias = "kept".into();
    let mut legacy = serde_json::to_value(&r).unwrap();
    for key in ["family_only", "open_created_worktree"] {
        legacy.as_object_mut().unwrap().remove(key);
    }
    legacy["entries"][id.to_string()]
        .as_object_mut()
        .unwrap()
        .remove("family");
    fs::write(
        root.join("repositories-v1.json"),
        serde_json::to_vec(&legacy).unwrap(),
    )
    .unwrap();
    let mut r = store.load_registry().unwrap();
    assert!(!r.family_only && !r.open_created_worktree);
    assert_eq!(r.register_worktree(root, &git, &git), Some(id));
    r.family_only = true;
    r.open_created_worktree = true;
    store.save_registry(&r).unwrap();
    let after = store.load_registry().unwrap();
    assert!(after.family_only && after.open_created_worktree);
    assert_eq!(after.entries[&id].alias, "kept");
    assert_eq!(after.entries[&id].family.as_deref(), Some(git.as_os_str()));
}
