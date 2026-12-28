//! Git transport and process lifetime for explicitly requested clones.
use super::Git;
use crate::{
    Cancel, Error, Repository, Result,
    provision::{CloneOptions, Stage},
};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

impl Git {
    pub(crate) fn clone_into(
        &self,
        dst: &Path,
        o: CloneOptions,
        c: &Cancel,
        mut stage: impl FnMut(Stage),
    ) -> Result<()> {
        let (source, protocol) = source(&o.source, c)?;

        if self.version(
            dst.parent().ok_or(Error::Destination)?,
            c,
            Duration::from_secs(5),
        )? < crate::cli::Version(2, 30, 0)
        {
            return Err(Error::Unsupported);
        }
        let temp = tempfile::tempdir()?;
        let mut cmd = Command::new(&self.executable);
        cmd.current_dir(temp.path()).env_clear();
        for key in [
            "PATH",
            "HOME",
            "USERPROFILE",
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "SSH_AUTH_SOCK",
        ] {
            if let Some(v) = std::env::var_os(key) {
                cmd.env(key, v);
            }
        }
        cmd.env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", protocol)
            .env("GIT_CEILING_DIRECTORIES", temp.path())
            .env("GIT_NO_LAZY_FETCH", "1")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -F none -o BatchMode=yes -o StrictHostKeyChecking=yes",
            )
            .env("GIT_SSH_VARIANT", "ssh")
            .args([
                "-c",
                "credential.helper=",
                "-c",
                "submodule.recurse=false",
                "clone",
                "--template=",
                "--no-local",
                "--no-recurse-submodules",
                "--quiet",
            ]);
        if !o.branch.is_empty() {
            cmd.arg("--branch").arg(o.branch);
        }
        if o.shallow {
            cmd.arg("--depth=1");
        }
        cmd.arg("--")
            .arg(source)
            .arg(dst)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        c.check()?;
        fs::create_dir(dst)?;
        let mut child = cmd.spawn()?;
        let start = Instant::now();
        stage(Stage::Cloning);
        loop {
            let check = c.check().and_then(|_| {
                if start.elapsed() > Duration::from_secs(3600) {
                    Err(Error::Timeout)
                } else {
                    child.try_wait().map_err(Into::into)
                }
            });
            match check {
                Ok(Some(status)) => {
                    if !status.success() {
                        return Err(Error::CloneFailed);
                    }
                    break;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(e) => {
                    #[cfg(unix)]
                    {
                        use rustix::process::{Pid, Signal, kill_process_group};
                        if let Some(pid) = Pid::from_raw(child.id() as i32) {
                            let _ = kill_process_group(pid, Signal::KILL);
                        }
                    }
                    #[cfg(windows)]
                    {
                        if let Some(root) = std::env::var_os("SystemRoot") {
                            let _ = Command::new(
                                std::path::PathBuf::from(root).join("System32/taskkill.exe"),
                            )
                            .args(["/T", "/F", "/PID", &child.id().to_string()])
                            .output();
                        }
                    }
                    let _ = child.kill();
                    child.wait()?;
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}

fn source(raw: &str, c: &Cancel) -> Result<(String, &'static str)> {
    if raw.is_empty() || raw.starts_with('-') || raw.chars().any(char::is_control) {
        return Err(Error::Source);
    }
    if !raw.contains("://") && (Path::new(raw).is_absolute() || !raw.contains(':')) {
        let r = Repository::open(raw, c)?;
        if Path::new(raw).canonicalize()? != r.location().root {
            return Err(Error::Source);
        }
        return Ok((
            url::Url::from_directory_path(&r.location().root)
                .map_err(|_| Error::Source)?
                .to_string(),
            "file",
        ));
    }
    let expanded = if !raw.contains("://") {
        let (host, path) = raw.split_once(':').ok_or(Error::Source)?;
        if host.matches('@').count() != 1
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "@.-_".contains(c))
            || path.is_empty()
        {
            return Err(Error::Source);
        }
        format!("ssh://{host}/{path}")
    } else {
        raw.to_owned()
    };
    let u = url::Url::parse(&expanded).map_err(|_| Error::Source)?;
    if u.host_str()
        .is_none_or(|s| s.starts_with('-') || s.contains('%'))
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || u.path().len() < 2
        || raw.contains(['\\', ' '])
    {
        return Err(Error::Source);
    }
    let protocol = match u.scheme() {
        "https" if u.username().is_empty() => "https",
        "ssh"
            if !u.username().starts_with('-')
                && u.username()
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) =>
        {
            "ssh"
        }
        _ => return Err(Error::Source),
    };
    Ok((
        if raw.contains("://") {
            u.to_string()
        } else {
            raw.to_owned()
        },
        protocol,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transports_without_network() {
        let c = Cancel::default();
        for (input, expected) in [
            ("git@example.org:org/project.git", "ssh"),
            ("ssh://git@example.org:2222/org/project", "ssh"),
            ("https://example.org/project", "https"),
        ] {
            assert_eq!(source(input, &c).unwrap().1, expected)
        }
        for input in [
            "http://example.org/repo",
            "ssh://git:secret@example.org/repo",
            "https://user@example.org/repo",
            "https://example.org/repo?token=secret",
            "ssh://-option/repo",
            "git@-option:repo",
            "git@example.org:a\nb",
        ] {
            let e = source(input, &c).unwrap_err();
            assert_eq!(e, Error::Source);
            assert!(!format!("{e:?} {e}").contains("secret"))
        }
    }
}
