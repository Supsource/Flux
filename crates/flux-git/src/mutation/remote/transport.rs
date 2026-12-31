use super::*;

fn trusted_bare(path: &Path, c: &Cancel) -> Result<String> {
    let r = crate::Repository::open(path, c).map_err(|_| Issue::Destination)?;
    let root = &r.location().root;
    if r.location().kind != crate::Kind::Bare || *root != path.canonicalize()? {
        return Err(Issue::Destination);
    }
    let dir = root.join("hooks");
    if dir.try_exists()?
        && (dir.is_symlink()
            || fs::read_dir(dir)?.any(|e| {
                e.is_err() || e.is_ok_and(|e| !e.file_name().to_string_lossy().ends_with(".sample"))
            }))
    {
        return Err(Issue::Hooks);
    }
    let cfg = root.join("config");
    if !cfg.symlink_metadata()?.is_file() || cfg.metadata()?.len() > 1024 * 1024 {
        return Err(Issue::UnsafeConfig);
    }
    let git = crate::cli::Git::discover()?;
    let mut cmd = Command::new(git.executable);
    cmd.env_clear()
        .current_dir(root)
        .args([
            "config",
            "--no-includes",
            "--file",
            "config",
            "--name-only",
            "--list",
        ])
        .stdin(Stdio::null());
    let keys = process::run(&mut cmd, Policy::Index, c)?;
    if text(&keys)?.lines().any(|k| {
        !matches!(
            k,
            "core.repositoryformatversion"
                | "core.filemode"
                | "core.bare"
                | "core.ignorecase"
                | "core.precomposeunicode"
                | "core.logallrefupdates"
                | "core.symlinks"
                | "receive.denynonfastforwards"
                | "receive.denydeletes"
                | "user.name"
                | "user.email"
        ) && !k.starts_with("remote.origin.")
    }) {
        return Err(Issue::UnsafeConfig);
    }
    url::Url::from_file_path(root)
        .map(String::from)
        .map_err(|_| Issue::Destination)
}

struct Transfer {
    dir: tempfile::TempDir,
    git: crate::cli::Git,
}
impl Transfer {
    fn new(b: &Backend) -> Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("flux-transfer-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir()?;
        let t = Self {
            dir,
            git: crate::cli::Git::discover()?,
        };
        let mut cmd = t.command("none");
        cmd.args([
            "init",
            "--bare",
            "--quiet",
            "--template=",
            "--initial-branch=flux-empty",
        ]);
        process::run(&mut cmd, Policy::Index, &b.cancel)?;
        Ok(t)
    }
    fn command(&self, protocol: &str) -> Command {
        let mut cmd = Command::new(&self.git.executable);
        cmd.env_clear()
            .current_dir(self.dir.path())
            .stdin(Stdio::null());
        for k in [
            "PATH",
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "SSH_AUTH_SOCK",
        ] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        cmd.env("HOME", self.dir.path())
            .env("USERPROFILE", self.dir.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env(
                "GIT_CEILING_DIRECTORIES",
                self.dir.path().parent().unwrap_or(self.dir.path()),
            )
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", protocol)
            .env("LC_ALL", "C")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -F none -o BatchMode=yes -o StrictHostKeyChecking=yes",
            )
            .env("GIT_SSH_VARIANT", "ssh")
            .args([
                "-c",
                "credential.helper=",
                "-c",
                "http.followRedirects=false",
                "-c",
                "maintenance.auto=false",
                "-c",
                "gc.auto=0",
                "-c",
                "submodule.recurse=false",
                "-c",
                "fetch.fsckObjects=true",
            ]);
        cmd
    }
    fn objects(&self, b: &Backend, protocol: &str) -> Command {
        let mut cmd = self.command(protocol);
        cmd.env("GIT_OBJECT_DIRECTORY", b.loc.common_dir.join("objects"));
        cmd
    }
}

impl State {
    pub fn execute(
        &self,
        name: &str,
        branch: &str,
        op: Operation,
        key: Option<Credential>,
        c: &Cancel,
        mut progress: impl FnMut(Stage),
    ) -> Result<Outcome> {
        progress(Stage::Checking);
        let _lease = Lease::take(&self.snapshot.location)?;
        let b = if op == Operation::Pull {
            Backend::new(&self.snapshot, c)?
        } else {
            Backend::inspect(&self.snapshot, c)?
        };
        self.current(&b)?;
        let remote = self.remote(name)?;
        let url = remote.destination(op.push_url())?;
        let protocol = config::protocol(url)?;
        let destination = if protocol == "file" {
            if url.starts_with("file:///") {
                let local = url::Url::parse(url)
                    .map_err(|_| Issue::Destination)?
                    .to_file_path()
                    .map_err(|_| Issue::Destination)?;
                trusted_bare(&local, c)?
            } else {
                trusted_bare(Path::new(url), c)?
            }
        } else {
            url.to_owned()
        };
        let cfg = b.config()?;
        if cfg.contains_key("core.hookspath")
            || cfg.keys().any(|k| k.starts_with("hook."))
            || b.loc
                .common_dir
                .join("hooks/reference-transaction")
                .try_exists()?
        {
            return Err(Issue::Hooks);
        }
        if b.loc.common_dir.join("shallow").try_exists()?
            || b.loc.common_dir.join("info/grafts").try_exists()?
            || b.loc.common_dir.join("objects").is_symlink()
            || b.loc
                .common_dir
                .join("objects/info/alternates")
                .try_exists()?
        {
            return Err(Issue::History);
        }
        if !matches!(op, Operation::Fetch { .. }) {
            check_name(branch, true)?
        }
        if op == Operation::Pull {
            self.check_pull(&b, name, branch)?;
        }
        let transfer = Transfer::new(&b)?;
        let mut cmd = transfer.objects(&b, protocol);
        let mut broker = key
            .map(|v| v.configure(&destination, &mut cmd))
            .transpose()?;
        let target = format!("refs/heads/{branch}");
        let write = op.writes_remote();
        let source = match &op {
            Operation::Member {
                tip,
                expected,
                rewrite,
            } => {
                if remote.destination(false)? != url
                    || self.incomplete
                    || branch.starts_with("refs/")
                    || self.refs.get(&target) != Some(tip)
                    || tip.len() != 40
                    || !tip.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(Issue::History);
                }
                if let Some(old) = expected {
                    if old.len() != 40
                        || !old.bytes().all(|v| v.is_ascii_hexdigit())
                        || self.tracking(name, branch) != Some(old)
                    {
                        return Err(Issue::History);
                    }
                    match counts(&b, tip, old)? {
                        Divergence::Counts { ahead, behind }
                            if ahead > 0 && (behind > 0) == *rewrite => {}
                        _ => return Err(Issue::History),
                    }
                } else if *rewrite {
                    return Err(Issue::History);
                }
                Some(tip.as_str())
            }
            _ => self.tip.as_deref(),
        };
        if write {
            if !matches!(op, Operation::Member { .. }) {
                self.local_branch()?;
            }
            if b.loc.common_dir.join("hooks/pre-push").try_exists()?
                || cfg.contains_key("push.gpgsign")
                || cfg.keys().any(|k| k.starts_with("push.pushoption"))
            {
                return Err(Issue::Hooks);
            }
            let tip = source.ok_or(Issue::Missing)?;
            cmd.args([
                "push",
                "--porcelain",
                "--no-follow-tags",
                "--recurse-submodules=no",
            ]);
            match &op {
                Operation::Member { expected, .. } => {
                    cmd.arg(format!(
                        "--force-with-lease={target}:{}",
                        expected.as_deref().unwrap_or_default()
                    ));
                }
                Operation::Lease { expected } => {
                    if remote.destination(false)? != url
                        || self.tracking(name, branch) != Some(expected)
                        || expected.len() != 40
                        || !expected.bytes().all(|b| b.is_ascii_hexdigit())
                        || !matches!(counts(&b, tip, expected)?, Divergence::Counts { .. })
                    {
                        return Err(Issue::History);
                    }
                    cmd.arg(format!("--force-with-lease={target}:{expected}"));
                }
                Operation::Publish { track } => {
                    if self.upstream.is_some() || (*track && remote.destination(false)? != url) {
                        return Err(Issue::UnsafeConfig);
                    }
                    cmd.arg(format!("--force-with-lease={target}:"));
                }
                _ => {}
            }
            cmd.arg("--")
                .arg(&destination)
                .arg(format!("{tip}:{target}"));
        } else if matches!(op, Operation::Verify { .. }) {
            cmd.args(["ls-remote", "--refs", "--", &destination, &target]);
        } else {
            if let Some(id) = &self.tip {
                fs::write(
                    transfer.dir.path().join("refs/heads/base"),
                    format!("{id}\n"),
                )?;
            }
            cmd.args([
                "fetch",
                "--no-write-fetch-head",
                "--no-tags",
                "--no-recurse-submodules",
                "--atomic",
                "--no-auto-maintenance",
                "--",
                &destination,
                "+refs/heads/*:refs/remotes/incoming/*",
            ]);
            if matches!(op, Operation::Fetch { tags: true, .. }) {
                cmd.arg("refs/tags/*:refs/tags/*");
            }
        }
        self.current(&b)?;
        progress(Stage::Connecting);
        let mut running = Running::start(&mut cmd, Policy::Transfer, c)?;
        let group = running.leader_id();
        progress(if write {
            Stage::Sending
        } else {
            Stage::Receiving
        });
        let (status, out) = running.transfer(|| {
            if let Some(v) = &mut broker {
                v.tick(group)
            }
        });
        drop(broker);
        if let Err(e) = status {
            if write {
                if out
                    .split(|v| *v == b'\n')
                    .any(|line| line.starts_with(b"!\t"))
                {
                    return Err(Issue::Rejected);
                }
                if matches!(
                    e,
                    Error::Timeout
                        | Error::Cancelled
                        | Error::Command(_)
                        | Error::Internal
                        | Error::OutputLimit
                        | Error::Io(_)
                ) {
                    return Err(Issue::Uncertain);
                }
            }
            return Err(Issue::Transport(e));
        }
        if matches!(op, Operation::Verify { .. }) {
            if out.is_empty() {
                return Ok(Outcome::Verified(None));
            }
            let (oid, r) = text(&out)?
                .trim_end()
                .split_once('\t')
                .ok_or(Issue::History)?;
            if r != target || oid.len() != 40 || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Issue::History);
            }
            return Ok(Outcome::Verified(Some(oid.into())));
        }
        progress(Stage::Updating);
        if write {
            let flag = out
                .split(|v| *v == b'\n')
                .find(|line| line.get(1) == Some(&b'\t'))
                .and_then(|line| line.first())
                .copied();
            if !matches!(flag, Some(b' ' | b'+' | b'*' | b'=')) {
                return Err(Issue::Uncertain);
            }
            if matches!(op, Operation::Publish { track: true }) {
                self.configure(
                    &b,
                    Edit::Track {
                        remote: name.into(),
                        branch: branch.into(),
                    },
                )
                .map_err(|_| Issue::Published)?;
            }
            if remote.destination(false)? == url {
                let key = format!("refs/remotes/{name}/{branch}");
                let old = self.tracking(name, branch).unwrap_or(ZERO);
                let tip = source.ok_or(Issue::Published)?;
                if old != tip {
                    publish(&b, &format!("update {key} {tip} {old}\n"))
                        .map_err(|_| Issue::Published)?;
                }
            }
            return Ok(if flag == Some(b'=') {
                Outcome::Current
            } else if matches!(op, Operation::Publish { .. }) {
                Outcome::Published
            } else {
                Outcome::Pushed
            });
        }
        self.current(&b)?;
        let data = process::run(
            transfer.objects(&b, "none").args([
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/remotes/incoming",
                "refs/tags",
            ]),
            Policy::Index,
            c,
        )?;
        let (changes, next) = self.install(&b, name, branch, &op, text(&data)?)?;
        if op == Operation::Pull {
            progress(Stage::Integrating);
            return self.integrate(&b, next.as_deref());
        }
        Ok(Outcome::Fetched(changes))
    }

    fn install(
        &self,
        b: &Backend,
        name: &str,
        branch: &str,
        op: &Operation,
        data: &str,
    ) -> Result<(Changes, Option<String>)> {
        let prefix = format!("refs/remotes/{name}/");
        let mut old: BTreeMap<_, _> = self
            .refs
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .collect();
        let mut changes = Changes::default();
        let mut batch = String::new();
        let mut next = None;
        for row in data.lines() {
            let (id, r) = row.split_once(' ').ok_or(Issue::History)?;
            if id.len() != 40 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Issue::History);
            }
            if let Some(tag) = r.strip_prefix("refs/tags/") {
                check_name(tag, true)?;
                match self.refs.get(r) {
                    None => {
                        batch.push_str(&format!("create {r} {id}\n"));
                        changes.tags += 1;
                    }
                    Some(v) if v != id => return Err(Issue::RefConflict),
                    _ => {}
                }
                continue;
            }
            let part = r
                .strip_prefix("refs/remotes/incoming/")
                .ok_or(Issue::History)?;
            check_name(part, true)?;
            if part == branch {
                next = Some(id.to_owned())
            }
            let key = format!("{prefix}{part}");
            let prev = old.remove(&key).map(String::as_str).unwrap_or(ZERO);
            if prev == id {
                continue;
            }
            if prev == ZERO {
                changes.new += 1
            } else if matches!(counts(b, prev, id)?, Divergence::Counts { ahead: 0, .. }) {
                changes.updated += 1
            } else {
                changes.forced += 1
            }
            batch.push_str(&format!("update {key} {id} {prev}\n"));
        }
        if matches!(op, Operation::Fetch { prune: true, .. }) {
            for (k, id) in old {
                check_name(&k[prefix.len()..], true)?;
                batch.push_str(&format!("delete {k} {id}\n"));
                changes.pruned += 1;
            }
        }
        if !batch.is_empty() {
            publish(b, &batch)?
        }
        Ok((changes, next))
    }
}
const ZERO: &str = "0000000000000000000000000000000000000000";
fn publish(b: &Backend, batch: &str) -> Result<()> {
    use std::io::{Seek, SeekFrom};
    b.cancel.check()?;
    let mut f = tempfile::tempfile()?;
    f.write_all(batch.as_bytes())?;
    f.seek(SeekFrom::Start(0))?;
    let mut cmd = b.cmd(&["update-ref", "--no-deref", "--stdin"]);
    cmd.stdin(f);
    process::run(&mut cmd, Policy::Reference, &Cancel::default())
        .map_err(|_| Issue::RefConflict)?;
    Ok(())
}
