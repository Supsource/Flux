//! Profile-local branch preferences and the publication write-ahead record.
use crate::Storage;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::SystemTime,
};

fn key(path: &Path) -> String {
    Sha256::digest(path.as_os_str().as_encoded_bytes())
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    worktree: String,
    destination: String,
    pub remote: String,
    pub branch: String,
    pub intended: String,
    pub expected: Option<String>,
    pub operation: String,
    started: SystemTime,
}
impl Pending {
    pub fn new(
        root: &Path,
        url: &str,
        remote: String,
        branch: String,
        intended: String,
        expected: Option<String>,
        operation: &str,
    ) -> Self {
        Self {
            worktree: key(root),
            destination: key(Path::new(url)),
            remote,
            branch,
            intended,
            expected,
            operation: operation.into(),
            started: SystemTime::now(),
        }
    }
    pub fn matches(&self, url: &str, branch: &str) -> bool {
        self.destination == key(Path::new(url)) && self.branch == branch
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Organization {
    #[serde(default)]
    pub issues: std::collections::BTreeMap<String, IssueLink>,
    pub favorites: std::collections::BTreeSet<String>,
    pub recent: Vec<String>,
    pub grouped: bool,
    #[serde(default)]
    pub last_deleted: Option<(String, String)>,
    #[serde(default)]
    previous: Option<(String, String, String)>,
    #[serde(skip)]
    pub previous_head: Option<(String, String)>,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct IssueLink {
    pub account: u64,
    pub repository: u64,
    pub number: u64,
    pub node: String,
    pub original: String,
}
impl Organization {
    pub fn remember_head(&mut self, dir: &Path, name: String, tip: String) {
        self.previous = Some((key(dir), name, tip))
    }
    pub fn select_worktree(&mut self, dir: &Path) {
        self.previous_head = self
            .previous
            .as_ref()
            .filter(|v| v.0 == key(dir))
            .map(|v| (v.1.clone(), v.2.clone()))
    }
    pub fn visit(&mut self, name: String) {
        self.recent.retain(|n| n != &name);
        self.recent.insert(0, name);
        self.recent.truncate(12)
    }
    pub fn rename(&mut self, old: &str, new: Option<String>) {
        if let Some(link) = self.issues.remove(old)
            && let Some(name) = &new
        {
            self.issues.insert(name.clone(), link);
        }
        if self.favorites.remove(old)
            && let Some(n) = &new
        {
            self.favorites.insert(n.clone());
        }
        if let Some(i) = self.recent.iter().position(|n| n == old) {
            self.recent.remove(i);
            if let Some(n) = new {
                self.recent.insert(i, n)
            }
        }
    }
}
fn read<T: DeserializeOwned>(p: &Path) -> io::Result<Option<T>> {
    match p.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() <= 4_194_304 => (),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    Ok(Some(serde_json::from_slice(&fs::read(p)?)?))
}
impl Storage {
    fn save_branch_data(&self, p: &Path, data: &impl Serialize, exclusive: bool) -> io::Result<()> {
        let bytes = serde_json::to_vec(data)?;
        if bytes.len() > 4_194_304 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::create_dir_all(&self.data)?;
        let mut f = tempfile::NamedTempFile::new_in(&self.data)?;
        f.write_all(&bytes)?;
        f.as_file().sync_all()?;
        if exclusive {
            f.persist_noclobber(p)?;
        } else {
            f.persist(p)?;
        }
        #[cfg(unix)]
        fs::File::open(&self.data)?.sync_all()?;
        Ok(())
    }
    /// Cover the gap between creating the record and taking the Git writer lease.
    pub fn publication_lock(&self, common: &Path) -> io::Result<fs::File> {
        fs::create_dir_all(&self.data)?;
        let path = self
            .data
            .join(format!("publishing-v1-{}.lock", key(common)));
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        lock.try_lock()?;
        Ok(lock)
    }
    fn journal(&self, common: &Path) -> std::path::PathBuf {
        self.data.join(format!("verify-v1-{}.json", key(common)))
    }
    pub fn pending(&self, common: &Path) -> io::Result<Option<Pending>> {
        read(&self.journal(common))
    }
    pub fn begin_push(&self, common: &Path, p: &Pending) -> io::Result<()> {
        self.save_branch_data(&self.journal(common), p, true)
    }
    pub fn resolve_push(&self, common: &Path, p: &Pending) -> io::Result<()> {
        if self.pending(common)?.as_ref() != Some(p) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::remove_file(self.journal(common))
    }
    pub fn organization(&self, common: &Path) -> io::Result<Organization> {
        Ok(read(&self.data.join(format!("branches-v1-{}.json", key(common))))?.unwrap_or_default())
    }
    pub fn save_organization(&self, common: &Path, o: &Organization) -> io::Result<()> {
        self.organization(common)?;
        self.save_branch_data(
            &self.data.join(format!("branches-v1-{}.json", key(common))),
            o,
            false,
        )
    }
}
#[test]
fn restart_and_rename() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let open = || Storage {
        data: root.into(),
        config: root.into(),
    };
    let p = Pending::new(
        root,
        "sensitive-address",
        "team".into(),
        "dev".into(),
        "a".into(),
        None,
        "publish",
    );
    let lock = open().publication_lock(root)?;
    assert!(open().publication_lock(root).is_err());
    drop(lock);
    open().begin_push(root, &p)?;
    assert!(open().begin_push(root, &p).is_err());
    let saved = open().pending(root)?.unwrap();
    assert!(!saved.matches("another", "dev") && !saved.matches("sensitive-address", "other"));
    assert!(saved.matches("sensitive-address", "dev"));
    assert!(!fs::read_to_string(open().journal(root))?.contains("sensitive-address"));
    open().resolve_push(root, &saved)?;
    assert!(open().pending(root)?.is_none());
    let mut o = Organization::default();
    o.visit("dev".into());
    o.favorites.insert("dev".into());
    o.rename("dev", Some("next".into()));
    open().save_organization(root, &o)?;
    o.remember_head(root, "refs/heads/dev".into(), "abc".into());
    open().save_organization(root, &o)?;
    let mut o = open().organization(root)?;
    o.select_worktree(&root.join("linked"));
    assert!(o.previous_head.is_none());
    o.select_worktree(root);
    assert_eq!(o.previous_head.unwrap().1, "abc");
    assert!(o.favorites.contains(&o.recent[0]));
    Ok(())
}

#[test]
fn issue_links_follow_reviewed_renames() {
    let mut org = Organization::default();
    org.issues.insert(
        "refs/heads/example".into(),
        IssueLink {
            account: 1,
            repository: 2,
            number: 17,
            node: "I_17".into(),
            original: "a".repeat(40),
        },
    );
    org.rename("refs/heads/example", Some("refs/heads/new".into()));
    let mut restored: Organization =
        serde_json::from_slice(&serde_json::to_vec(&org).unwrap()).unwrap();
    assert_eq!(restored.issues["refs/heads/new"].number, 17);
    restored.rename("refs/heads/new", None);
    assert!(restored.issues.is_empty());
}

/// Exclusive family-scoped intent. Never replay on startup.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorktreeRecord {
    pub source: std::path::PathBuf,
    pub destination: std::path::PathBuf,
    pub head: String,
    pub branch: Option<String>,
    pub action: String,
    pub started: SystemTime,
}
impl Storage {
    fn worktree_file(&self, common: &Path) -> std::path::PathBuf {
        self.data.join(format!("worktree-v1-{}.json", key(common)))
    }
    pub fn pending_worktree(&self, common: &Path) -> io::Result<Option<WorktreeRecord>> {
        read(&self.worktree_file(common))
    }
    pub fn begin_worktree(&self, common: &Path, record: &WorktreeRecord) -> io::Result<()> {
        self.save_branch_data(&self.worktree_file(common), record, true)
    }
    pub fn resolve_worktree(&self, common: &Path, reviewed: &WorktreeRecord) -> io::Result<()> {
        if self.pending_worktree(common)?.as_ref() != Some(reviewed) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::remove_file(self.worktree_file(common))
    }
}
#[test]
fn interrupted_worktree_requires_exact_review() -> io::Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let open = || Storage {
        data: root.into(),
        config: root.into(),
    };
    let mut r = WorktreeRecord {
        source: root.into(),
        destination: root.join("next"),
        branch: None,
        head: "a".into(),
        action: "create".into(),
        started: SystemTime::now(),
    };
    open().begin_worktree(root, &r)?;
    assert!(open().begin_worktree(root, &r).is_err());
    r.head = "b".into();
    assert!(open().resolve_worktree(root, &r).is_err());
    let saved = open().pending_worktree(root)?.unwrap();
    assert_eq!(saved.head, "a");
    open().resolve_worktree(root, &saved)?;
    assert!(open().pending_worktree(root)?.is_none());
    Ok(())
}
