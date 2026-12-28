//! Explicit compatibility probes and clone transport. Repository inspection does not spawn Git.
mod clone;
use crate::{Cancel, Error, Result};
use std::{
    env,
    ffi::OsStr,
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Git {
    pub(crate) executable: PathBuf,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version {
    pub fn porcelain_v2(self) -> bool {
        self >= Self(2, 11, 0)
    }
}

impl Git {
    pub fn discover() -> Result<Self> {
        let paths = env::var_os("PATH").ok_or(Error::MissingGit)?;
        for dir in env::split_paths(&paths).filter(|p| p.is_absolute()) {
            let file = dir.join(if cfg!(windows) { "git.exe" } else { "git" });
            if file.is_file() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if file.metadata()?.permissions().mode() & 0o111 == 0 {
                        continue;
                    }
                }
                return Ok(Self { executable: file });
            }
        }
        Err(Error::MissingGit)
    }
    pub fn version(&self, cwd: &Path, cancel: &Cancel, timeout: Duration) -> Result<Version> {
        let out = self.run(cwd, &["--version".as_ref()], cancel, timeout)?;
        let text = std::str::from_utf8(&out).map_err(|_| Error::Unsupported)?;
        let mut parts = text
            .trim()
            .strip_prefix("git version ")
            .ok_or(Error::Unsupported)?
            .split(['.', ' ', '-']);
        let mut number = || {
            parts
                .next()
                .and_then(|p| p.parse().ok())
                .ok_or(Error::Unsupported)
        };
        Ok(Version(number()?, number()?, number()?))
    }
    /// Check the installed Git's reference syntax rules without touching any refs.
    pub fn check_reference(
        &self,
        cwd: &Path,
        name: &OsStr,
        cancel: &Cancel,
        timeout: Duration,
    ) -> Result<()> {
        if !name.as_encoded_bytes().starts_with(b"refs/") {
            return Err(Error::Invalid);
        }
        self.run(cwd, &["check-ref-format".as_ref(), name], cancel, timeout)
            .map(drop)
    }
    fn run(
        &self,
        cwd: &Path,
        args: &[&OsStr],
        cancel: &Cancel,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        cancel.check()?;
        let cwd = cwd.canonicalize()?;
        if !cwd.is_dir() {
            return Err(Error::Invalid);
        }
        // Separate anonymous files prevent either stream from filling a pipe and blocking cancellation.
        let mut out = tempfile::tempfile()?;
        let err = tempfile::tempfile()?;
        let mut cmd = Command::new(&self.executable);
        cmd.current_dir(&cwd).env_clear();
        #[cfg(windows)]
        for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(v) = env::var_os(key) {
                cmd.env(key, v);
            }
        }
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        cmd.env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", null)
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .arg("--no-pager")
            .args(args)
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(err);
        let start = Instant::now();
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::MissingGit
            } else {
                e.into()
            }
        })?;
        loop {
            let result = cancel.check().and_then(|_| {
                if start.elapsed() >= timeout {
                    Err(Error::Timeout)
                } else {
                    child.try_wait().map_err(Into::into)
                }
            });
            match result {
                Ok(Some(exit)) if exit.success() => break,
                Ok(Some(exit)) => return Err(Error::Command(exit.code())),
                Ok(None) => std::thread::sleep(Duration::from_millis(3)),
                Err(e) => {
                    let _ = child.kill();
                    child.wait()?;
                    return Err(e);
                }
            }
        }
        out.rewind()?;
        let mut bytes = Vec::new();
        out.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_binary() {
        let dir = tempfile::tempdir().unwrap();
        let git = Git {
            executable: dir.path().join("missing"),
        };
        assert_eq!(
            git.version(dir.path(), &Cancel::default(), Duration::from_secs(1)),
            Err(Error::MissingGit)
        )
    }
}
