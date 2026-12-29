use super::*;
use crate::{Head, ObjectId};
use std::{collections::HashMap, process::Stdio};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub email: String,
}
impl Person {
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self
                .email
                .split_once('@')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('@'))
            && !self.email.contains(char::is_whitespace)
            && [&self.name, &self.email].iter().all(|v| {
                v.trim() == v.as_str()
                    && !v.contains(['<', '>', '\0', '\n', '\r'])
                    && !v.chars().any(char::is_control)
            })
    }
    fn read(cfg: &HashMap<String, String>, key: &str) -> Self {
        let field = |k: &str| {
            cfg.get(&format!("{key}.{k}"))
                .or_else(|| cfg.get(&format!("user.{k}")))
                .cloned()
                .unwrap_or_default()
        };
        Self {
            name: field("name"),
            email: field("email"),
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub author: Person,
    pub committer: Person,
    pub policy: Option<Failure>,
    pub previous_message: Option<String>,
    pub shared: bool,
    original: Option<(Person, String)>,
    parents: Vec<String>,
    tree: Option<String>,
    config_stamp: Option<[u8; 32]>,
}
impl CommitInfo {
    pub fn read(s: &Snapshot, c: &Cancel) -> Result<Self> {
        validate(s, c)?;
        let b = Backend::new(s, c)?;
        Self::inspect(s, &b)
    }
    pub fn configure(&self, s: &Snapshot, p: Person, c: &Cancel) -> Receipt {
        configure_checked(s, p, c, Some(self))
    }
    pub fn can_amend(&self) -> bool {
        self.original.is_some() && self.parents.len() <= 1 && self.previous_message.is_some()
    }
    pub(super) fn inspect(s: &Snapshot, b: &Backend) -> Result<Self> {
        let file = b.loc.common_dir.join("config");
        let config_stamp = fingerprint(&file)?;
        let cfg = b.config()?;
        if fingerprint(&file)? != config_stamp {
            return Err(Failure::Stale);
        }
        let mut policy = None;
        if cfg.contains_key("core.hookspath") || cfg.keys().any(|k| k.starts_with("hook.")) {
            policy = Some(Failure::Hooks)
        }
        for name in [
            "pre-commit",
            "prepare-commit-msg",
            "commit-msg",
            "post-commit",
            "post-rewrite",
            "reference-transaction",
            "post-index-change",
        ] {
            if b.loc.common_dir.join("hooks").join(name).try_exists()? {
                policy = Some(Failure::Hooks)
            }
        }
        if cfg
            .get("commit.gpgsign")
            .is_some_and(|v| !matches!(v.to_lowercase().as_str(), "false" | "off" | "no" | "0"))
        {
            policy = Some(Failure::Signing)
        }
        if cfg
            .get("i18n.commitencoding")
            .is_some_and(|v| !v.eq_ignore_ascii_case("utf-8"))
        {
            policy = Some(Failure::Unsupported)
        }
        let mut info = Self {
            config_stamp,
            author: Person::read(&cfg, "author"),
            committer: Person::read(&cfg, "committer"),
            policy,
            original: None,
            previous_message: None,
            parents: vec![],
            tree: None,
            shared: false,
        };
        if let Some(head) = s.metadata.head.commit() {
            let raw = b.run(&["cat-file", "commit", &head.id.0], &[])?;
            let header = raw
                .windows(2)
                .position(|w| w == b"\n\n")
                .ok_or(Failure::Git)?;
            let hdr = std::str::from_utf8(&raw[..header]).map_err(|_| Failure::Unsupported)?;
            for line in hdr.lines() {
                if let Some(p) = line.strip_prefix("parent ") {
                    info.parents.push(p.into())
                }
                if let Some(t) = line.strip_prefix("tree ") {
                    info.tree = Some(t.into())
                }
                if let Some(v) = line.strip_prefix("author ")
                    && let Some((name, rest)) = v.rsplit_once(" <")
                    && let Some((email, date)) = rest.split_once("> ")
                {
                    let person = Person {
                        name: name.into(),
                        email: email.into(),
                    };
                    if person.valid() {
                        info.original = Some((person, date.into()))
                    }
                }
            }
            if !hdr
                .lines()
                .any(|l| l.starts_with("gpgsig") || l.starts_with("encoding "))
            {
                info.previous_message = String::from_utf8(raw[header + 2..].to_vec()).ok()
            }
            // Remote-tracking refs may arrive after the snapshot was taken.
            info.shared = !b
                .run(
                    &[
                        "for-each-ref",
                        "--count=1",
                        "--format=%(objectname)",
                        "--contains",
                        &head.id.0,
                        "refs/remotes/",
                    ],
                    &[],
                )?
                .is_empty();
        }
        Ok(info)
    }
    pub fn author_for(&self, amend: bool) -> &Person {
        if amend && let Some((p, _)) = &self.original {
            return p;
        }
        &self.author
    }
}
/// Only writes the repository's shared local config. No user or system writes.
pub fn configure(s: &Snapshot, p: Person, c: &Cancel) -> Receipt {
    configure_checked(s, p, c, None)
}
fn configure_checked(
    s: &Snapshot,
    p: Person,
    c: &Cancel,
    expected: Option<&CommitInfo>,
) -> Receipt {
    transact(s, c, |_, _| {
        if !p.valid() {
            return Err(Failure::Identity);
        }
        let b = Backend::new(s, c)?;
        let path = b.loc.common_dir.join("config");
        if !path.symlink_metadata()?.is_file() {
            return Err(Failure::Unsupported);
        }
        let mut lock = Lock::at(path.with_file_name("config.lock")).map_err(|_| Failure::Busy)?;
        let before = fs::read(&path)?;
        if expected.is_some_and(|i| i.config_stamp != Some(Sha256::digest(&before).into())) {
            return Err(Failure::Stale);
        }
        let scratch = b.index.with_file_name("config");
        fs::write(&scratch, &before)?;
        for (k, v) in [("user.name", p.name), ("user.email", p.email)] {
            crate::process::run(
                b.cmd(&["config", "--file"])
                    .arg(&scratch)
                    .args(["--replace-all", k, &v]),
                crate::process::Policy::Index,
                c,
            )?;
        }
        let updated = fs::read(scratch)?;
        lock.file.write_all(&updated)?;
        lock.file.sync_all()?;
        validate(s, c)?;
        if fs::read(&path)? != before || !lock.matches() {
            return Err(Failure::Stale);
        }
        fs::rename(&lock.path, &path)?;
        lock.owned = false;
        if fs::read(&path).ok() != Some(updated) {
            return Err(Failure::Unknown);
        }
        Ok(Effect::Configured)
    })
}

pub struct CommitPlan {
    s: Arc<Snapshot>,
    expected: CommitInfo,
    message: String,
    amend: bool,
}
impl CommitPlan {
    pub fn new(
        s: Arc<Snapshot>,
        expected: CommitInfo,
        subject: &str,
        body: &str,
        amend: bool,
    ) -> Result<Self> {
        if subject.trim().is_empty() || subject.contains(['\n', '\r', '\0']) || body.contains('\0')
        {
            return Err(Failure::Message);
        }
        if let Some(e) = expected.policy {
            return Err(e);
        }
        if !expected.author_for(amend).valid() || !expected.committer.valid() {
            return Err(Failure::Identity);
        }
        if amend && !expected.can_amend() {
            return Err(Failure::Unsupported);
        }
        if !amend && s.status.as_ref().is_none_or(|v| v.summary.staged == 0) {
            return Err(Failure::Empty);
        }
        let mut message = subject.to_string();
        if !body.is_empty() {
            message.push_str("\n\n");
            message.push_str(body)
        }
        if !message.ends_with('\n') {
            message.push('\n')
        }
        Ok(Self {
            s,
            expected,
            message,
            amend,
        })
    }
    pub fn execute(self, c: &Cancel) -> Receipt {
        let s = &self.s;
        let mut receipt = transact(s, c, |_, lock| {
            let b = Backend::new(s, c)?;
            let info = CommitInfo::inspect(s, &b)?;
            if let Some(e) = info.policy {
                return Err(e);
            }
            if info != self.expected {
                return Err(Failure::Stale);
            }
            let tree = oid(b.run(&["write-tree"], &[])?)?;
            if !self.amend && info.tree.as_ref() == Some(&tree) {
                return Err(Failure::Empty);
            }
            let mut cmd = b.cmd(&["commit-tree", "--no-gpg-sign", &tree]);
            let head = s.metadata.head.commit();
            if self.amend {
                if let Some(p) = info.parents.first() {
                    cmd.arg("-p").arg(p);
                }
                let (_, date) = info.original.as_ref().ok_or(Failure::Unsupported)?;
                cmd.env("GIT_AUTHOR_DATE", date);
            } else if let Some(h) = head {
                cmd.arg("-p").arg(&h.id.0);
            }
            let mut msg = tempfile::tempfile()?;
            msg.write_all(self.message.as_bytes())?;
            use std::io::Seek;
            msg.rewind()?;
            let author = info.author_for(self.amend);
            cmd.env("GIT_AUTHOR_NAME", &author.name)
                .env("GIT_AUTHOR_EMAIL", &author.email)
                .env("GIT_COMMITTER_NAME", &info.committer.name)
                .env("GIT_COMMITTER_EMAIL", &info.committer.email)
                .stdin(msg);
            let id = oid(crate::process::run(
                &mut cmd,
                crate::process::Policy::Commit,
                c,
            )?)?;
            if head.is_some_and(|h| h.id.0 == id) {
                return Err(Failure::Empty);
            }
            validate(s, c)?;
            if CommitInfo::inspect(s, &b)? != info {
                return Err(Failure::Stale);
            }
            let old = head
                .map(|v| v.id.0.clone())
                .unwrap_or_else(|| "0".repeat(id.len()));
            c.check()?;
            update(&b, lock, s, &old, &id)?;
            Ok(Effect::Commit(ObjectId(id)))
        });
        if !self.amend
            && let Head::Attached(branch, parent) = &s.metadata.head
            && let Ok(Effect::Commit(id)) = &receipt.result
        {
            receipt.undo = Some(Undo {
                identity: s.location.id.clone(),
                branch: branch.clone(),
                current: id.clone(),
                parent: parent.id.clone(),
                index: s.index_stamp,
            });
        }
        receipt
    }
}
fn oid(bytes: Vec<u8>) -> Result<String> {
    let s = String::from_utf8(bytes).map_err(|_| Failure::Git)?;
    let s = s.trim();
    if !matches!(s.len(), 40 | 64) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::Git);
    }
    Ok(s.into())
}
fn update(b: &Backend, lock: &Lock, s: &Snapshot, old: &str, new: &str) -> Result<()> {
    let head = &s.metadata.head;
    use crate::process::{Policy, Running};
    let mut cmd = b.cmd(&["update-ref", "--stdin", "-m", "Flux commit"]);
    cmd.stdin(Stdio::piped());
    let mut child = Running::start(&mut cmd, Policy::Reference, &b.cancel)?;
    child
        .prepare(format!("start\nupdate HEAD {new} {old}\nprepare\n").as_bytes())
        .map_err(|e| match e {
            Error::Command(_) | Error::Changed => Failure::RefLock,
            other => other.into(),
        })?;
    let bytes = fs::read(b.loc.git_dir.join("HEAD"))?;
    let expected = match head {
        Head::Detached(_) => old.as_bytes().to_vec(),
        Head::Unborn(n) | Head::Attached(n, _) => [b"ref: refs/heads/".as_slice(), &n.0].concat(),
    };
    if bytes.trim_ascii() != expected {
        return Err(Failure::Stale);
    }
    validate(s, &b.cancel)?;
    if !lock.matches() {
        return Err(Failure::IndexLock);
    }
    b.cancel.check()?;
    child.publish().map_err(|_| Failure::Unknown)?;
    let mut verify = b.cmd(&["rev-parse", "HEAD"]);
    if crate::process::run(&mut verify, Policy::Reference, &Cancel::default())
        .ok()
        .and_then(|v| oid(v).ok())
        .as_deref()
        != Some(new)
    {
        return Err(Failure::Unknown);
    }
    Ok(())
}

/// Session capability issued only for a successful ordinary branch commit.
#[derive(Clone, Debug)]
pub struct Undo {
    identity: crate::Identity,
    branch: crate::Branch,
    current: ObjectId,
    parent: ObjectId,
    index: Option<[u8; 32]>,
}
impl Undo {
    pub fn matches(&self, s: &Snapshot) -> bool {
        s.location.id == self.identity
            && s.index_stamp == self.index
            && s.metadata.head.branch() == Some(&self.branch)
            && s.metadata
                .head
                .commit()
                .is_some_and(|c| c.id == self.current)
            && s.metadata.operation.is_none()
    }
    pub fn execute(self, s: &Snapshot, c: &Cancel) -> Receipt {
        transact(s, c, |_, lock| {
            if !self.matches(s) {
                return Err(Failure::Stale);
            }
            let b = Backend::new(s, c)?;
            let info = CommitInfo::inspect(s, &b)?;
            if info.shared
                || info.parents.as_slice() != [self.parent.0.as_str()]
                || info.policy.is_some()
            {
                return Err(Failure::Unsupported);
            }
            validate(s, c)?;
            update(&b, lock, s, &self.current.0, &self.parent.0)?;
            Ok(Effect::Undone(self.parent))
        })
    }
}
