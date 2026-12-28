//! A Git credential capability bound to one canonical repository.
use crate::{Error, Result};
use zeroize::Zeroizing;

pub struct Credential {
    path: String,
    token: Zeroizing<String>,
}

pub fn github_path(url: &str) -> Option<&str> {
    let path = url.strip_prefix("https://github.com/")?;
    let (owner, name) = path.strip_suffix(".git")?.split_once('/')?;
    let valid = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.len() <= 100
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    (valid(owner) && valid(name)).then_some(path)
}

impl Credential {
    pub fn github(url: &str, token: Zeroizing<String>) -> Result<Self> {
        let path = github_path(url).ok_or(Error::Source)?;
        if token.is_empty() || token.len() > 2048 || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Invalid);
        }
        Ok(Self {
            path: path.into(),
            token,
        })
    }
    pub(crate) fn configure(self, url: &str, cmd: &mut std::process::Command) -> Result<Broker> {
        if github_path(url) != Some(&self.path) {
            return Err(Error::Source);
        }
        #[cfg(unix)]
        {
            Broker::start(self, cmd)
        }
        #[cfg(not(unix))]
        {
            let _ = (cmd, self.token);
            Err(Error::Unsupported)
        }
    }
}
#[cfg(not(unix))]
pub(crate) struct Broker;
#[cfg(not(unix))]
impl Broker {
    pub fn tick(&mut self, _group: u32) {}
}

#[cfg(unix)]
pub(crate) use local::Broker;
#[cfg(unix)]
pub use local::helper;
#[cfg(unix)]
mod local {
    use super::*;
    use std::{
        io::{self, BufRead, Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        time::Duration,
    };

    fn peer_group(stream: &UnixStream) -> Option<u32> {
        use nix::sys::socket::{getsockopt, sockopt};
        #[cfg(target_os = "macos")]
        let raw = getsockopt(stream, sockopt::LocalPeerPid).ok()?;
        #[cfg(target_os = "linux")]
        let raw = getsockopt(stream, sockopt::PeerCredentials).ok()?.pid();
        let pid = rustix::process::Pid::from_raw(raw)?;
        rustix::process::getpgid(Some(pid))
            .ok()
            .map(|g| g.as_raw_nonzero().get() as u32)
    }
    const SOCKET: &str = "FLUX_GIT_SOCKET";
    pub(crate) struct Broker {
        listener: UnixListener,
        _dir: tempfile::TempDir,
        credential: Option<Credential>,
    }
    impl Broker {
        pub fn start(credential: Credential, cmd: &mut std::process::Command) -> Result<Self> {
            let dir = tempfile::Builder::new()
                .permissions(std::fs::Permissions::from_mode(0o700))
                .rand_bytes(24)
                .tempdir_in("/tmp")?;
            let path = dir.path().join("git");
            let listener = UnixListener::bind(&path)?;
            listener.set_nonblocking(true)?;
            cmd.env(SOCKET, path)
                .env("FLUX_GIT_PROGRAM", std::env::current_exe()?)
                .args([
                    "-c",
                    "credential.useHttpPath=true",
                    "-c",
                    "http.followRedirects=false",
                    "-c",
                    r#"credential.helper=!exec "$FLUX_GIT_PROGRAM" --flux-credential"#,
                ]);
            Ok(Self {
                listener,
                _dir: dir,
                credential: Some(credential),
            })
        }
        pub fn tick(&mut self, group: u32) {
            if let Ok((mut stream, _)) = self.listener.accept()
                && peer_group(&stream) == Some(group)
            {
                let _ = self.answer(&mut stream);
            }
        }
        fn answer(&mut self, stream: &mut UnixStream) -> io::Result<()> {
            let Some(key) = &self.credential else {
                return Ok(());
            };
            stream.set_read_timeout(Some(Duration::from_millis(300)))?;
            stream.set_write_timeout(Some(Duration::from_millis(300)))?;
            let expected = format!("protocol=https\nhost=github.com\npath={}\n", key.path);
            let mut request = Vec::new();
            stream.take(8193).read_to_end(&mut request)?;
            if request == expected.as_bytes() {
                stream.write_all(b"username=x-access-token\npassword=")?;
                stream.write_all(key.token.as_bytes())?;
                stream.write_all(b"\n\n")?;
                self.credential = None;
            }
            Ok(())
        }
    }
    // Invoked by Git before logging or application initialization.
    pub fn helper() -> io::Result<()> {
        if std::env::args_os().nth(2).as_deref() != Some("get".as_ref()) {
            return Ok(());
        }
        let mut request = Vec::new();
        let mut input = io::stdin().lock().take(8192);
        loop {
            let start = request.len();
            if input.read_until(b'\n', &mut request)? == 0 {
                if input.limit() == 0 {
                    return Ok(());
                }
                break;
            }
            if request[start..].starts_with(b"capability[]=")
                || request[start..].starts_with(b"wwwauth[]=")
            {
                request.truncate(start);
                continue;
            }
            if &request[start..] == b"\n" {
                request.truncate(start);
                break;
            }
        }
        let mut stream =
            UnixStream::connect(std::env::var_os(SOCKET).ok_or(io::ErrorKind::InvalidInput)?)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        stream.write_all(&request)?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut reply = Zeroizing::new(Vec::with_capacity(4096));
        stream.take(4096).read_to_end(&mut reply)?;
        io::stdout().write_all(&reply)
    }

    #[test]
    fn exact_once() {
        let mut cmd = std::process::Command::new("git");
        let key = Credential::github(
            "https://github.com/a/b.git",
            Zeroizing::new("synthetic".into()),
        )
        .unwrap();
        let mut broker = Broker::start(key, &mut cmd).unwrap();
        assert!(!format!("{cmd:?}").contains("synthetic"));
        let group = rustix::process::getpgrp().as_raw_nonzero().get() as u32;
        for (host, path, group, ok) in [
            ("github.com", "a/b.git", 0, false),
            ("github.com.evil", "a/b.git", group, false),
            ("github.com", "b/a.git", group, false),
            ("github.com", "a/b.git", group, true),
            ("github.com", "a/b.git", group, false),
        ] {
            let mut s = UnixStream::connect(broker._dir.path().join("git")).unwrap();
            write!(s, "protocol=https\nhost={host}\npath={path}\n").unwrap();
            s.shutdown(std::net::Shutdown::Write).unwrap();
            broker.tick(group);
            let mut reply = String::new();
            let _ = s.read_to_string(&mut reply);
            assert_eq!(reply.contains("synthetic"), ok);
        }
    }
}
