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
            Request::Repos(t, page) => {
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
            r#"[{"full_name":"demo/private","private":true}]"#,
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
