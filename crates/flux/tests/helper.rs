//! Real Git + desktop helper. Only synthetic input, no network or credential store.
#![cfg(unix)]
use std::{
    io::{Read, Write},
    os::unix::net::UnixListener,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn credential_fill() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let path = dir.path().join("socket");
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = Command::new("git")
        .current_dir(dir.path())
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", dir.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("FLUX_GIT_PROGRAM", env!("CARGO_BIN_EXE_flux"))
        .env("FLUX_GIT_SOCKET", path)
        .args([
            "-c",
            "credential.useHttpPath=true",
            "-c",
            r#"credential.helper=!exec "$FLUX_GIT_PROGRAM" --flux-credential"#,
            "credential",
            "fill",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"url=https://github.com/a/b.git\n\n")
        .unwrap();
    let start = Instant::now();
    loop {
        if let Ok((mut socket, _)) = listener.accept() {
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = String::new();
            socket.read_to_string(&mut request).unwrap();
            assert_eq!(request, "protocol=https\nhost=github.com\npath=a/b.git\n");
            socket
                .write_all(b"username=x-access-token\npassword=synthetic\n\n")
                .unwrap();
            break;
        }
        if child.try_wait().unwrap().is_some() || start.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("helper did not connect")
        }
        std::thread::sleep(Duration::from_millis(10))
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert!(
        output
            .stdout
            .windows(18)
            .any(|w| w == b"password=synthetic")
    );
}
