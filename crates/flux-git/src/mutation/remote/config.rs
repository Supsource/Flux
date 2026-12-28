use super::*;
pub(super) fn protocol(raw: &str) -> Result<&'static str> {
    if ["ghp_", "github_pat_", "ghs_", "ghu_", "gho_", "ghr_"]
        .iter()
        .any(|prefix| raw.contains(*prefix))
        || raw.is_empty()
        || raw
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        || raw.contains(['?', '#'])
    {
        return Err(Issue::Destination);
    }
    if raw.starts_with("file:///")
        && url::Url::parse(raw).is_ok_and(|u| u.host().is_none() && u.to_file_path().is_ok())
    {
        return Ok("file");
    }
    if Path::new(raw).is_absolute() && !raw.starts_with('\\') && !raw.starts_with("//") {
        return Ok("file");
    }
    let expanded;
    let value = if raw.contains("://") {
        raw
    } else {
        let (host, path) = raw.split_once(':').ok_or(Issue::Destination)?;
        if !host.contains('@') || host.contains('/') {
            return Err(Issue::Destination);
        }
        expanded = format!("ssh://{host}/{path}");
        &expanded
    };
    let u = url::Url::parse(value).map_err(|_| Issue::Destination)?;
    if u.host_str().is_none_or(|s| s.starts_with('-'))
        || u.password().is_some()
        || u.path().len() < 2
        || !value.is_ascii()
        || value.contains(['%', '\\', ' '])
        || value.contains("/../")
        || value.contains("/./")
    {
        return Err(Issue::Destination);
    }
    match u.scheme() {
        "https"
            if u.username().is_empty() && !value.contains('@') && value.starts_with("https://") =>
        {
            Ok("https")
        }
        "ssh"
            if !u.username().starts_with('-')
                && u.username()
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                && value.starts_with("ssh://") =>
        {
            Ok("ssh")
        }
        _ => Err(Issue::Destination),
    }
}
fn spec(name: &str) -> String {
    format!("+refs/heads/*:refs/remotes/{name}/*")
}
fn bytes(path: &Path) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return Err(Issue::UnsafeConfig);
    }
    Ok(fs::read(path)?)
}
type Configuration = ([u8; 32], Vec<Remote>, bool, Option<String>);
pub(super) fn read(b: &Backend, s: &Snapshot) -> Result<Configuration> {
    let path = b.loc.common_dir.join("config");
    let before = bytes(&path)?;
    let raw = b.run(&["config", "--null", "--list", "--includes"], &[])?;
    let local = b.run(
        &["config", "--local", "--null", "--list", "--no-includes"],
        &[],
    )?;
    let relevant = |data: &[u8]| {
        data.split(|b| *b == 0)
            .filter(|v| v.starts_with(b"remote.") || v.starts_with(b"branch."))
            .map(|v| v.to_vec())
            .collect::<Vec<_>>()
    };
    let mut blocked = relevant(&raw) != relevant(&local);
    let mut default = None;
    let mut branch_default = None;
    let push_key = s
        .metadata
        .head
        .branch()
        .and_then(|b| text(&b.0).ok())
        .map(|b| format!("branch.{b}.pushremote"));
    let mut seen = std::collections::HashSet::new();
    for item in raw.split(|b| *b == 0) {
        if let Some((k, v)) = text(item)?.split_once('\n')
            && check_name(v, false).is_ok()
        {
            if k == "remote.pushdefault" {
                default = Some(v.to_owned())
            }
            if push_key.as_deref() == Some(k) {
                branch_default = Some(v.to_owned())
            }
        }
        let key =
            text(item.split(|b| *b == b'\n').next().unwrap_or_default())?.to_ascii_lowercase();
        blocked |= key.starts_with("url.")
            || key.starts_with("include.")
            || key.starts_with("includeif.")
            || key.starts_with("extensions.")
            || key.ends_with(".promisor")
            || (key.starts_with("branch.")
                && (key.ends_with(".remote") || key.ends_with(".merge"))
                && !seen.insert(key));
    }
    let mut by_name = BTreeMap::new();
    for r in &s.metadata.remotes {
        let name = text(&r.name)?;
        check_name(name, false)?;
        by_name.insert(
            name,
            Remote {
                name: name.into(),
                fetch: vec![],
                push: vec![],
                refspecs: vec![],
                supported: true,
            },
        );
    }
    for row in local.split(|b| *b == 0) {
        let Some(row) = row.strip_prefix(b"remote.") else {
            continue;
        };
        let (key, v) = text(row)?.split_once('\n').ok_or(Issue::UnsafeConfig)?;
        let Some((name, k)) = key.rsplit_once('.') else {
            continue;
        };
        let remote = by_name.get_mut(name).ok_or(Issue::UnsafeConfig)?;
        match k {
            "url" | "pushurl" => {
                let safe = if protocol(v).is_ok() {
                    v.to_owned()
                } else {
                    remote.supported = false;
                    "[blocked URL]".into()
                };
                if k == "url" {
                    remote.fetch.push(safe)
                } else {
                    remote.push.push(safe)
                }
            }
            "fetch" => {
                if v == spec(name) {
                    remote.refspecs.push(v.into())
                } else {
                    remote.supported = false;
                    remote.refspecs.push("[custom mapping]".into())
                }
            }
            _ => remote.supported = false,
        }
    }
    let mut remotes = Vec::with_capacity(by_name.len());
    for mut remote in by_name.into_values() {
        remote.supported &=
            remote.fetch.len() == 1 && remote.push.len() <= 1 && remote.refspecs.len() == 1;
        remotes.push(remote)
    }
    if before != bytes(&path)? {
        return Err(Failure::Stale.into());
    }
    Ok((
        Sha256::digest(before).into(),
        remotes,
        blocked,
        branch_default.or(default),
    ))
}

impl State {
    pub fn edit(&self, edit: Edit, c: &Cancel) -> Result<()> {
        let _lease = Lease::take(&self.snapshot.location)?;
        let b = Backend::inspect(&self.snapshot, c)?;
        self.configure(&b, edit)
    }
    pub(super) fn configure(&self, b: &Backend, edit: Edit) -> Result<()> {
        let path = b.loc.common_dir.join("config");
        let mut lock = Lock::at(path.with_file_name("config.lock")).map_err(|_| Failure::Busy)?;
        self.current(b)?;
        let before = bytes(&path)?;
        if <[u8; 32]>::from(Sha256::digest(&before)) != self.stamp {
            return Err(Failure::Stale.into());
        }
        let tmp = b.index.with_file_name("remote-config");
        fs::write(&tmp, &before)?;
        let set = |args: &[&str]| -> Result<()> {
            process::run(
                b.cmd(&["config", "--file"]).arg(&tmp).args(args),
                Policy::Index,
                &b.cancel,
            )?;
            Ok(())
        };
        let available = |name: &str| -> Result<()> {
            check_name(name, false)?;
            if self
                .remotes
                .iter()
                .any(|r| r.name.eq_ignore_ascii_case(name))
                || self
                    .refs
                    .keys()
                    .any(|k| k.starts_with(&format!("refs/remotes/{name}/")))
            {
                return Err(Issue::InvalidName);
            }
            Ok(())
        };
        match edit {
            Edit::Add { name, url } => {
                available(&name)?;
                protocol(&url)?;
                set(&["--add", &format!("remote.{name}.url"), &url])?;
                set(&["--add", &format!("remote.{name}.fetch"), &spec(&name)])?;
            }
            Edit::Urls { name, url, push } => {
                let r = self.remote(&name)?;
                r.destination(false)?;
                protocol(&url)?;
                set(&[&format!("remote.{name}.url"), &url])?;
                let key = format!("remote.{name}.pushurl");
                if let Some(v) = push {
                    protocol(&v)?;
                    set(&[&key, &v])?
                } else if !r.push.is_empty() {
                    set(&["--unset", &key])?
                }
            }
            Edit::Rename { from, to } => {
                self.remote(&from)?.destination(false)?;
                available(&to)?;
                set(&[
                    "--rename-section",
                    &format!("remote.{from}"),
                    &format!("remote.{to}"),
                ])?;
                set(&[&format!("remote.{to}.fetch"), &spec(&to)])?;
            }
            Edit::Remove(name) => {
                self.remote(&name)?.destination(false)?;
                set(&["--remove-section", &format!("remote.{name}")])?
            }
            Edit::Track { remote, branch } => {
                self.remote(&remote)?.destination(false)?;
                let local = self.local_branch()?;
                check_name(&branch, true)?;
                set(&[&format!("branch.{local}.remote"), &remote])?;
                set(&[
                    &format!("branch.{local}.merge"),
                    &format!("refs/heads/{branch}"),
                ])?;
            }
        }
        let updated = bytes(&tmp)?;
        lock.file.write_all(&updated)?;
        lock.file.sync_all()?;
        self.current(b)?;
        if !lock.matches() || bytes(&path)? != before {
            return Err(Failure::Stale.into());
        }
        fs::rename(&lock.path, &path)?;
        lock.owned = false;
        if bytes(&path).ok() != Some(updated) {
            return Err(Failure::Unknown.into());
        }
        Ok(())
    }
    pub(super) fn local_branch(&self) -> Result<&str> {
        let branch = self.branch.as_deref().ok_or(Issue::Missing)?;
        check_name(branch, true)?;
        if self.tip.is_none()
            || fs::read(self.snapshot.location.git_dir.join("HEAD"))?
                != format!("ref: refs/heads/{branch}\n").as_bytes()
        {
            return Err(Issue::Missing);
        }
        Ok(branch)
    }
}
