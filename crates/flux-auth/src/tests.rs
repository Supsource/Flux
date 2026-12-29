use super::*;
use std::{cell::RefCell, collections::VecDeque};

#[derive(Default)]
struct Memory(RefCell<BTreeMap<u64, Vec<u8>>>, Option<Error>);
impl Vault for Memory {
    fn get(&self, id: u64) -> Result<Grant> {
        if let Some(e) = self.1 {
            return Err(e);
        }
        decode(self.0.borrow().get(&id).ok_or(Error::Missing)?)
    }
    fn put(&self, id: u64, g: &Grant) -> Result<()> {
        if let Some(e) = self.1 {
            return Err(e);
        }
        self.0
            .borrow_mut()
            .insert(id, serde_json::to_vec(g).unwrap());
        Ok(())
    }
    fn delete(&self, id: u64) -> Result<()> {
        self.0.borrow_mut().remove(&id);
        Ok(())
    }
}
struct Mock(RefCell<VecDeque<&'static str>>);
impl Http for Mock {
    fn send(&self, r: Request) -> Result<Zeroizing<Vec<u8>>> {
        match r {
            Request::Repos(t, page, _) => {
                assert_eq!(page, 2);
                assert!(t == "synthetic-b")
            }
            Request::Refresh(_, t) => assert!(t == "rotation"),
            Request::Poll(_, code) => assert!(code == "demo"),
            _ => {}
        }
        let body = self.0.borrow_mut().pop_front().ok_or(Error::Network)?;
        Ok(Zeroizing::new(body.as_bytes().to_vec()))
    }
}
fn service(path: &Path, replies: &[&'static str]) -> Service {
    Service {
        path: path.into(),
        client: "IvSynthetic".into(),
        vault: Box::<Memory>::default(),
        http: Box::new(Mock(RefCell::new(replies.iter().copied().collect()))),
    }
}
const DEVICE: &str = r#"{"device_code":"demo","user_code":"DEMO-ONLY","verification_uri":"https://github.com/login/device","interval":1,"expires_in":60}"#;
const A: &str = r#"{"id":1,"login":"first"}"#;
const B: &str = r#"{"id":2,"login":"second"}"#;
const GRANT: &str = r#"{"access_token":"synthetic-a"}"#;
const URL: &str = "https://github.com/a/b.git";
fn token() -> Grant {
    decode(GRANT.as_bytes()).unwrap()
}

#[test]
fn lifecycle_and_routing() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("accounts");
    let s = service(
        &path,
        &[
            DEVICE,
            GRANT,
            A,
            B,
            r#"{"id":1,"login":"renamed"}"#,
            B,
            B,
            r#"[{"id":88,"owner":{"id":2,"login":"demo","type":"User"},"archived":false,"fork":false,"disabled":false,"full_name":"demo/private","private":true}]"#,
            B,
            r#"{"access_token":"rotated","refresh_token":"replacement"}"#,
            A,
        ],
    );
    let c = Cancel::default();
    let mut a = s
        .execute(Action::Connect(None), &c, |code| {
            assert_eq!(code, "DEMO-ONLY")
        })
        .unwrap()
        .accounts;
    let mut b = token();
    b.access_token = "synthetic-b".into();
    s.verify(&mut a, None, Some(b), &c).unwrap();
    s.verify(&mut a, None, Some(token()), &c).unwrap();
    assert_eq!(a.users.len(), 2);
    assert_eq!(a.users[&1].login, "renamed");
    assert_eq!(
        s.verify(&mut a, Some(1), Some(token()), &c).err(),
        Some(Error::Mismatch)
    );
    let run = |action| s.execute(action, &c, |_| panic!());
    run(Action::Default(2)).unwrap();
    assert_eq!(load(&path).unwrap().primary, Some(2));
    let reply = run(Action::Browse(2, 2)).unwrap();
    assert!(reply.repos[0].private && reply.repos[0].matches("demo"));
    assert!(s.credential(2, URL, &c).is_ok());
    let a = reply.accounts;
    assert_eq!(a.resolve(URL, None, None, None), Ok(2));
    assert_eq!(a.resolve(URL, None, None, Some(1)), Ok(1));
    assert_eq!(a.resolve(URL, None, Some(2), Some(1)), Ok(2));
    assert_eq!(a.resolve(URL, Some(1), Some(2), Some(1)), Ok(1));
    assert_eq!(a.resolve(URL, None, Some(3), None), Err(Error::Missing));
    for bad in [
        "git@github.com:a/b",
        "https://github.com.evil/a/b.git",
        "https://github.com@evil/a/b.git",
        "https://github.com/a/../b.git",
        "https://github.com/a/%2f.git",
    ] {
        assert_eq!(a.resolve(bad, Some(1), None, None), Err(Error::Destination))
    }
    let mut expired = token();
    expired.expires_in = Some(1);
    expired.refresh_token = "rotation".into();
    s.vault.put(1, &expired).unwrap();
    run(Action::Validate(1)).unwrap();
    assert!(s.vault.get(1).unwrap().refresh_token == "replacement");
    assert!(s.vault.get(2).unwrap().access_token == "synthetic-b");
    let disk = std::fs::read_to_string(&path).unwrap();
    assert!(
        !["synthetic", "rotated", "replacement", "token"]
            .iter()
            .any(|s| disk.contains(s))
    );
    let a = run(Action::Remove(2)).unwrap().accounts;
    assert_eq!(a.resolve(URL, None, None, None), Err(Error::Missing));
    assert!(s.vault.get(2).is_err() && s.vault.get(1).is_ok());
    assert_eq!(
        service(&path, &[])
            .execute(Action::Validate(1), &c, |_| {})
            .err(),
        Some(Error::Missing)
    );
    std::fs::write(&path, b"{").unwrap();
    assert_eq!(load(&path).err(), Some(Error::Metadata));
}

#[test]
fn no_plaintext_fallback() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("data");
    let c = Cancel::default();
    for e in [Error::Storage, Error::Locked] {
        let mut s = service(&path, &[A]);
        s.vault = Box::new(Memory(Default::default(), Some(e)));
        assert_eq!(
            s.verify(&mut Accounts::default(), None, Some(token()), &c)
                .err(),
            Some(e)
        );
        assert!(!path.exists())
    }
    std::fs::create_dir(&path).unwrap();
    let s = service(&path, &[A]);
    assert_eq!(
        s.verify(&mut Accounts::default(), None, Some(token()), &c)
            .err(),
        Some(Error::Metadata)
    );
    assert_eq!(s.vault.get(1).err(), Some(Error::Missing));
}

#[test]
fn cancel_and_bounds() {
    let mut s = service(Path::new("unused"), &[DEVICE, "malformed"]);
    s.client.clear();
    assert_eq!(s.configured(), Err(Error::Configuration));
    let c = Cancel::default();
    assert_eq!(
        api::authorize(&*s.http, "test", &c, |_| c.cancel()).err(),
        Some(Error::Cancelled)
    );
    for e in [Error::Response, Error::Network] {
        assert_eq!(
            api::authorize(&*s.http, "test", &Cancel::default(), |_| {}).err(),
            Some(e)
        )
    }
    assert!(page_data(&vec![b' '; 1024 * 1024 + 1]).is_err());
    assert!(page_data(br#"[{"full_name":"org/../name","private":true}]"#).is_err());
    assert!(
        page_data(
            format!(
                "[{}]",
                [r#"{"full_name":"a/b","private":false}"#; 31].join(",")
            )
            .as_bytes()
        )
        .is_err()
    );
}

const UPSTREAM: &str = r#"{"id":71,"full_name":"org/demo","owner":{"id":10,"login":"org","type":"Organization"},"visibility":"public","private":false,"disabled":false,"fork":false,"archived":false,"permissions":{"push":false,"pull":true,"admin":false}}"#;
const FORK: &str = r#"{"id":72,"full_name":"first/demo","owner":{"id":1,"login":"first","type":"User"},"visibility":"public","private":false,"disabled":false,"fork":true,"archived":false,"parent":{"id":71,"full_name":"org/demo"}}"#;
#[test]
fn repository_identity_and_filters() {
    let page = format!("[{UPSTREAM},{FORK}]");
    let rows = page_data(page.as_bytes()).unwrap();
    assert!(rows[0].matches("org: owner:org demo public:"));
    assert!(!rows[0].matches("private:"));
    assert_eq!(rows[0].access(), "Read");
    assert!(rows[1].matches("fork:"));
    assert!(page_data(format!("[{FORK},{FORK}]").as_bytes()).is_err());
    assert!(page_data(page.replace("org/demo", "wrong/demo").as_bytes()).is_err());
    for good in [
        "git@github.com:org/demo.git",
        "https://github.com/org/demo",
        "ssh://git@github.com/org/demo.git",
    ] {
        assert_eq!(remote_name(good), Ok("org/demo"))
    }
    for bad in [
        "https://github.com.evil/org/demo",
        "https://u@github.com/org/demo",
        "git@github.com:../demo",
        "https://github.com/org/demo?token=1",
    ] {
        assert!(remote_name(bad).is_err())
    }
    let tmp = tempfile::tempdir().unwrap();
    let s = service(&tmp.path().join("data"), &[UPSTREAM, UPSTREAM]);
    assert!(matches!(
        s.lookup("fixture", "org/demo", Some(3)),
        Err(Error::Mismatch)
    ));
    assert!(s.lookup("fixture", "ORG/demo", Some(71)).is_ok());
}
#[test]
fn fork_receipts_and_uncertain_submission() {
    let c = Cancel::default();
    let mut plan = Publication {
        owner: "first".into(),
        account: 1,
        name: "demo".into(),
        private: false,
        source: Source::Fork {
            full_name: "org/demo".into(),
            id: 71,
        },
    };
    for (replies, ok) in [
        (vec![A, A, UPSTREAM, FORK, FORK, A], true),
        (vec![A, A, UPSTREAM], false),
        (vec![A, A, UPSTREAM, FORK, UPSTREAM, A], false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data");
        let s = service(&file, &replies);
        let mut accounts = Accounts::default();
        s.verify(&mut accounts, None, Some(token()), &c).unwrap();
        let result = s.publish(&plan, &mut accounts, &c);
        if ok {
            assert_eq!(result.unwrap().id, 72)
        } else {
            assert_eq!(result.err(), Some(Error::Submitted))
        }
        if ok {
            let verified = service(&file, &[A, FORK]);
            verified.vault.put(1, &token()).unwrap();
            assert_eq!(verified.publish(&plan, &mut accounts, &c).unwrap().id, 72);
        }
        let restart = service(&file, &[A]);
        restart.vault.put(1, &token()).unwrap();
        assert_eq!(
            restart.publish(&plan, &mut accounts, &c).err(),
            Some(Error::Submitted)
        );
    }
    plan.name = "../demo".into();
    assert!(plan.destination().is_err());
}

#[test]
fn personal_creation_is_empty_and_detects_head_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("fixture");
    std::fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let mut cmd = std::process::Command::new("git");
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", tmp.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", tmp.path().join("unused"))
            .current_dir(&root);
        #[cfg(windows)]
        for k in ["SystemRoot", "TEMP", "TMP"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let out = cmd
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.hooksPath=disabled",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        out.stdout
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "--allow-empty", "-m", "first"]);
    let c = Cancel::default();
    let snap = flux_git::Repository::open(&root, &c)
        .unwrap()
        .snapshot(0, Default::default(), &c)
        .unwrap();
    let plan = Publication {
        owner: "first".into(),
        account: 1,
        name: "demo".into(),
        private: true,
        source: Source::Empty(snap.into()),
    };
    const EMPTY: &str = r#"{"id":73,"full_name":"first/demo","owner":{"id":1,"login":"first","type":"User"},"private":true,"disabled":false,"fork":false,"archived":false}"#;
    let s = service(&tmp.path().join("users"), &[A, A, EMPTY, EMPTY, A]);
    let mut a = Accounts::default();
    s.verify(&mut a, None, Some(token()), &c).unwrap();
    let old = git(&["rev-parse", "HEAD"]);
    assert_eq!(s.publish(&plan, &mut a, &c).unwrap().id, 73);
    assert!(git(&["remote"]).is_empty());
    assert_eq!(old, git(&["rev-parse", "HEAD"]));
    git(&["commit", "--allow-empty", "-m", "second"]);
    assert_eq!(
        s.publish(
            &Publication {
                name: "other".into(),
                ..plan
            },
            &mut a,
            &c
        )
        .err(),
        Some(Error::Destination)
    );
}
#[test]
fn cancelled_rotation_preserves_verified_replacement() {
    struct Rotate(Cancel);
    impl Http for Rotate {
        fn send(&self, r: Request) -> Result<Zeroizing<Vec<u8>>> {
            let raw = match r {
                Request::Refresh(..) => {
                    self.0.cancel();
                    r#"{"access_token":"rotated","refresh_token":"replacement"}"#
                }
                Request::User(_) => A,
                _ => return Err(Error::Response),
            };
            Ok(Zeroizing::new(raw.as_bytes().to_vec()))
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let c = Cancel::default();
    let mut s = service(&tmp.path().join("users"), &[A]);
    let mut a = Accounts::default();
    s.verify(&mut a, None, Some(token()), &c).unwrap();
    let mut old = token();
    old.expires_in = Some(1);
    old.refresh_token = "rotation".into();
    s.vault.put(1, &old).unwrap();
    s.http = Box::new(Rotate(c.clone()));
    s.verify(&mut a, Some(1), None, &c).unwrap();
    assert_eq!(check(&c), Err(Error::Cancelled));
    assert!(s.vault.get(1).unwrap().refresh_token == "replacement")
}
