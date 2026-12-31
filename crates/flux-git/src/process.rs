//! Private Git execution boundary. Never attach arguments or process output to errors.
use crate::{Cancel, Error, Result};
#[cfg(windows)]
use command_group::{CommandGroup, GroupChild};
#[cfg(unix)]
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub(crate) enum Policy {
    Probe(Duration),
    Index,
    Commit,
    Reference,
    Clone,
    Transfer,
}
impl Policy {
    fn deadline(self) -> Duration {
        Duration::from_secs(match self {
            Self::Probe(t) => return t,
            Self::Index => 120,
            Self::Commit => 180,
            Self::Reference => 30,
            Self::Clone | Self::Transfer => 3600,
        })
    }
    fn limit(self) -> usize {
        match self {
            Self::Probe(_) | Self::Reference => 4096,
            Self::Clone => 64 * 1024,
            Self::Transfer => 8 * 1024 * 1024,
            Self::Commit => 8 * 1024 * 1024,
            Self::Index => 64 * 1024 * 1024,
        }
    }
}

// Keep the leader unreaped until its group has been signalled. Its PID cannot be reused.
struct Owner {
    #[cfg(unix)]
    child: Child,
    #[cfg(windows)]
    child: GroupChild,
    reaped: bool,
}
impl Owner {
    fn spawn(cmd: &mut Command) -> io::Result<Self> {
        #[cfg(unix)]
        let child = {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0).spawn()?
        };
        #[cfg(windows)]
        let child = cmd.group().kill_on_drop(true).spawn()?;
        Ok(Self {
            child,
            reaped: false,
        })
    }
    fn leader(&mut self) -> &mut Child {
        #[cfg(unix)]
        {
            &mut self.child
        }
        #[cfg(windows)]
        {
            self.child.inner()
        }
    }
    #[cfg(unix)]
    fn pid(&self) -> io::Result<Pid> {
        Pid::from_raw(self.child.id() as i32).ok_or_else(|| io::Error::other("invalid process id"))
    }
    fn exited(&mut self) -> io::Result<bool> {
        #[cfg(unix)]
        {
            let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            match waitid(WaitId::Pid(self.pid()?), flags) {
                Ok(status) => Ok(status.is_some()),
                Err(rustix::io::Errno::INTR) => Ok(false),
                Err(e) => Err(e.into()),
            }
        }
        #[cfg(windows)]
        {
            Ok(self.leader().try_wait()?.is_some())
        }
    }
    fn finish(&mut self) -> io::Result<std::process::ExitStatus> {
        #[cfg(unix)]
        if let Ok(pid) = self.pid() {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        #[cfg(windows)]
        let _ = self.child.kill();
        let status = self.leader().wait()?;
        self.reaped = true;
        Ok(status)
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        if !self.reaped {
            #[cfg(unix)]
            if let Ok(pid) = self.pid() {
                let _ = kill_process_group(pid, Signal::TERM);
                for _ in 0..10 {
                    if self.exited().unwrap_or(false) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
            let _ = self.finish();
        }
    }
}

// Classify bounded chunks in the drain thread. Never retain or forward diagnostic text.
fn transport_hint(bytes: &[u8]) -> Option<Error> {
    let has = |needle: &str| bytes.windows(needle.len()).any(|b| b == needle.as_bytes());
    if has("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        Some(Error::SshHostChanged)
    } else if has("Host key verification failed") {
        Some(Error::SshUnknown)
    } else if has("Permission denied (") || has("sign_and_send_pubkey") {
        Some(Error::SshDenied)
    } else if has("ssh: not found") || has("cannot run ssh") || has("ssh: command not found") {
        Some(Error::SshUnavailable)
    } else if has("Could not resolve hostname") || has("Bad configuration option") {
        Some(Error::SshConfig)
    } else if has("Authentication failed")
        || has("could not read Username")
        || has("returned error: 403")
    {
        Some(Error::TransportDenied)
    } else if has("Connection timed out") {
        Some(Error::Timeout)
    } else {
        None
    }
}
enum Event {
    Data(Vec<u8>),
    Diagnostic(usize, Option<Error>),
    Eof,
    Failed,
}
fn drain(
    mut pipe: impl Read + Send + 'static,
    out: bool,
    classify: bool,
    tx: SyncSender<Event>,
) -> io::Result<()> {
    thread::Builder::new()
        .name("git-pipe".into())
        .spawn(move || {
            let mut buf = [0; 16384];
            loop {
                let event = match pipe.read(&mut buf) {
                    Ok(0) => {
                        let _ = tx.send(Event::Eof);
                        break;
                    }
                    Ok(n) if out => Event::Data(buf[..n].to_vec()),
                    Ok(n) => Event::Diagnostic(
                        n,
                        if classify {
                            transport_hint(&buf[..n])
                        } else {
                            None
                        },
                    ),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        let _ = tx.send(Event::Failed);
                        break;
                    }
                };
                if tx.send(event).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}
pub(crate) struct Running {
    owner: Owner,
    rx: Receiver<Event>,
    out: Vec<u8>,
    diagnostics: usize,
    hint: Option<Error>,
    closed: u8,
    policy: Policy,
    started: Instant,
    cancel: Cancel,
    status: Option<std::process::ExitStatus>,
}
impl Running {
    pub(crate) fn start(cmd: &mut Command, policy: Policy, c: &Cancel) -> Result<Self> {
        c.check()?;
        let started = Instant::now();
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut owner = Owner::spawn(cmd).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                Error::MissingGit
            } else {
                e.into()
            }
        })?;
        let (tx, rx) = mpsc::sync_channel(8);
        drain(
            owner.leader().stdout.take().ok_or(Error::Internal)?,
            true,
            false,
            tx.clone(),
        )?;
        drain(
            owner.leader().stderr.take().ok_or(Error::Internal)?,
            false,
            matches!(policy, Policy::Clone | Policy::Transfer),
            tx,
        )?;
        Ok(Self {
            owner,
            rx,
            out: vec![],
            diagnostics: 0,
            hint: None,
            closed: 0,
            policy,
            started,
            cancel: c.clone(),
            status: None,
        })
    }
    pub(crate) fn transfer(mut self, mut tick: impl FnMut()) -> (Result<()>, Vec<u8>) {
        let status = loop {
            match self.poll() {
                Ok(false) => tick(),
                Ok(true) => break Ok(()),
                Err(e) => break Err(e),
            }
        };
        (status, self.out)
    }
    pub(crate) fn begin_page(&mut self) {
        self.started = Instant::now()
    }
    pub(crate) fn chunk(&mut self) -> Result<Option<Vec<u8>>> {
        while self.out.is_empty() {
            if self.poll()? {
                return Ok(None);
            }
        }
        Ok(Some(std::mem::take(&mut self.out)))
    }
    fn poll(&mut self) -> Result<bool> {
        self.cancel.check()?;
        if self.started.elapsed() >= self.policy.deadline() {
            return Err(Error::Timeout);
        }
        if self.status.is_none() && self.owner.exited()? {
            self.status = Some(self.owner.finish()?);
        }
        if self.closed == 2 {
            if let Some(status) = self.status {
                return if status.success() {
                    Ok(true)
                } else {
                    Err(self.hint.unwrap_or(Error::Command(status.code())))
                };
            }
            thread::sleep(Duration::from_millis(1));
            return Ok(false);
        }
        match self.rx.recv_timeout(Duration::from_millis(5)) {
            Ok(Event::Data(data)) => {
                if self.out.len() + data.len() > self.policy.limit() {
                    return Err(Error::OutputLimit);
                }
                self.out.extend(data);
            }
            Ok(Event::Diagnostic(n, hint)) => {
                if matches!(self.policy, Policy::Clone | Policy::Transfer) && self.hint.is_none() {
                    self.hint = hint;
                }
                self.diagnostics += n;
                if self.diagnostics > 8 * 1024 * 1024 {
                    return Err(Error::OutputLimit);
                }
            }
            Ok(Event::Eof) => self.closed += 1,
            Err(RecvTimeoutError::Timeout) => (),
            _ => return Err(Error::Internal),
        }
        Ok(false)
    }
    pub(crate) fn leader_id(&mut self) -> u32 {
        self.owner.leader().id()
    }
    pub(crate) fn finish(self) -> Result<Vec<u8>> {
        self.finish_with(|| {})
    }
    pub(crate) fn finish_with(mut self, mut tick: impl FnMut()) -> Result<Vec<u8>> {
        while !self.poll()? {
            tick()
        }
        Ok(self.out)
    }
    // Fixed-size messages only. Bulk input is rewound anonymous storage.
    pub(crate) fn prepare(&mut self, request: &[u8]) -> Result<()> {
        // Bounded batch of expected-value updates and protection checks for a stack.
        if request.len() > 8192 {
            return Err(Error::Invalid);
        }
        self.owner
            .leader()
            .stdin
            .as_mut()
            .ok_or(Error::Internal)?
            .write_all(request)?;
        let ack = b"start: ok\nprepare: ok\n";
        while self.out.len() < ack.len() {
            if self.poll()? || !ack.starts_with(&self.out) {
                return Err(Error::Changed);
            }
        }
        self.out.clear();
        self.cancel.check()
    }
    // Release a prepared verification lock without writing a reflog entry.
    pub(crate) fn abort(mut self) -> Result<()> {
        self.owner
            .leader()
            .stdin
            .take()
            .ok_or(Error::Internal)?
            .write_all(b"abort\n")?;
        if self.finish()? != b"abort: ok\n" {
            return Err(Error::Changed);
        }
        Ok(())
    }
    pub(crate) fn publish(mut self) -> Result<()> {
        // After commit is sent, ignore cancellation and give Git its own deadline.
        self.cancel = Cancel::default();
        self.started = Instant::now();
        self.owner
            .leader()
            .stdin
            .take()
            .ok_or(Error::Internal)?
            .write_all(b"commit\n")?;
        if self.finish()? != b"commit: ok\n" {
            return Err(Error::Changed);
        }
        Ok(())
    }
}
pub(crate) fn run(cmd: &mut Command, policy: Policy, c: &Cancel) -> Result<Vec<u8>> {
    Running::start(cmd, policy, c)?.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(mode: &str) -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "process::tests::helper", "--nocapture"])
            .env("FLUX_TEST_PROCESS", mode)
            .stdin(Stdio::null());
        cmd
    }
    #[test]
    fn helper() {
        let Ok(mode) = std::env::var("FLUX_TEST_PROCESS") else {
            return;
        };
        match mode.as_str() {
            "burst" => {
                for _ in 0..128 {
                    io::stdout().write_all(&[b'x'; 8192]).unwrap();
                    io::stderr().write_all(&[b'y'; 8192]).unwrap();
                }
            }
            "exit" => {
                eprintln!("private-example.invalid");
                std::process::exit(27)
            }
            "hang" => thread::sleep(Duration::from_secs(10)),
            "descendant" => {
                thread::sleep(Duration::from_millis(700));
                std::fs::write("leaked", b"unexpected").unwrap();
            }
            "parent" => {
                let mut child = fixture("descendant").spawn().unwrap();
                std::fs::write("started", b"ready").unwrap();
                child.wait().unwrap();
            }
            "prompt" => assert_eq!(io::stdin().read(&mut [0]).unwrap(), 0),
            _ => panic!(),
        }
    }
    #[test]
    fn streams_and_exit() {
        let c = Cancel::default();
        let out = run(&mut fixture("burst"), Policy::Index, &c).unwrap();
        assert!(out.len() >= 1024 * 1024);
        assert_eq!(
            run(&mut fixture("burst"), Policy::Reference, &c),
            Err(Error::OutputLimit)
        );
        let e = run(&mut fixture("exit"), Policy::Index, &c).unwrap_err();
        assert_eq!(e, Error::Command(Some(27)));
        assert!(!format!("{e:?} {e}").contains("private"));
        run(&mut fixture("prompt"), Policy::Index, &c).unwrap();
    }
    #[test]
    fn unexpected_protocol_reply_cannot_be_success() {
        let mut cmd = fixture("exit");
        cmd.stdin(Stdio::piped());
        let child = Running::start(&mut cmd, Policy::Reference, &Cancel::default()).unwrap();
        assert!(child.publish().is_err());
    }
    #[test]
    fn deadlines_and_cancellation() {
        let c = Cancel::default();
        let start = Instant::now();
        assert_eq!(
            run(
                &mut fixture("hang"),
                Policy::Probe(Duration::from_millis(100)),
                &c
            ),
            Err(Error::Timeout)
        );
        let child = Running::start(&mut fixture("hang"), Policy::Commit, &c).unwrap();
        c.cancel();
        assert_eq!(child.finish(), Err(Error::Cancelled));
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    #[test]
    fn dropping_owner_stops_descendants() {
        let dir = tempfile::tempdir().unwrap();
        let child = Running::start(
            fixture("parent").current_dir(dir.path()),
            Policy::Clone,
            &Cancel::default(),
        )
        .unwrap();
        let start = Instant::now();
        while !dir.path().join("started").exists() {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
        }
        drop(child);
        thread::sleep(Duration::from_millis(850));
        assert!(!dir.path().join("leaked").exists());
    }
}
