mod support;
use flux_git::{Cancel, Error, Head, Repository, provision::*};
use support::Fixture;
fn request(f: &Fixture, name: &str, operation: Operation) -> Request {
    Request {
        parent: f.temp.path().into(),
        name: name.into(),
        operation,
    }
}
fn create() -> Operation {
    Operation::Create(Create {
        branch: "trunk".into(),
        readme: true,
        ignore: Ignore::Rust,
        license: License::Mit,
        ..Default::default()
    })
}
fn clone(source: &str) -> Operation {
    Operation::Clone(CloneOptions {
        source: source.into(),
        branch: "main".into(),
        shallow: true,
    })
}
#[test]
fn explicit_operations() {
    let f = Fixture::new();
    let c = Cancel::default();
    let run = |r: Request| r.run(&c, |_| {});
    for name in ["..", "bad/name", "", " .git"] {
        assert_eq!(run(request(&f, name, create())), Err(Error::Destination))
    }
    let p = run(request(&f, "Library", create())).unwrap();
    let r = Repository::open(&p, &c).unwrap();
    assert!(matches!(r.metadata(&c).unwrap().head,Head::Unborn(b) if b.0==b"trunk"));
    assert_eq!(
        r.status(Default::default(), &c).unwrap().summary.untracked,
        3
    );
    assert!(
        std::fs::read_to_string(p.join("LICENSE"))
            .unwrap()
            .contains("[year]")
    );
    assert_eq!(
        run(request(&f, "Library", create())),
        Err(Error::Destination)
    );
    let mut req = request(&f, "nested", create());
    req.parent = f.root.clone();
    assert_eq!(run(req), Err(Error::Nested));
    let mut inside = request(&f, "forbidden", create());
    inside.parent = f.root.join(".git");
    assert_eq!(run(inside), Err(Error::Destination));
    let mut invalid = request(&f, "empty", create());
    invalid.parent = f.root.join("absent");
    assert!(run(invalid).is_err());
    assert!(!f.root.join("absent").exists());
    let mut nested = request(
        &f,
        "nested",
        Operation::Create(Create {
            branch: "main".into(),
            nested: true,
            ..Default::default()
        }),
    );
    nested.parent = f.root.clone();
    let inner = run(nested).unwrap();
    assert!(inner.join(".git").is_dir());
    assert!(!inner.join("LICENSE").exists());
    let existing = f.temp.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    std::fs::write(existing.join("README.md"), "original").unwrap();
    let init = |readme| {
        Operation::Create(Create {
            branch: "main".into(),
            existing: true,
            readme,
            ..Default::default()
        })
    };
    assert_eq!(
        run(request(&f, "existing", init(true))),
        Err(Error::Destination)
    );
    assert!(!existing.join(".git").exists());
    run(request(&f, "existing", init(false))).unwrap();
    assert_eq!(
        std::fs::read(existing.join("README.md")).unwrap(),
        b"original"
    );
    assert_eq!(
        run(request(
            &f,
            "invalid",
            Operation::Create(Create {
                branch: "bad..ref".into(),
                ..Default::default()
            })
        )),
        Err(Error::Branch)
    );
    // Commit in a separate fixture so the newly created unborn child remains untouched.
    let f = Fixture::new();
    f.write("a", "first");
    f.commit();
    f.write("a", "second");
    f.commit();
    let src = f.root.to_str().unwrap();
    let mut stages = vec![];
    let dst = request(&f, "Clone", clone(src))
        .run(&c, |stage| {
            stages.push(stage);
            assert_eq!(run(request(&f, "Clone", clone(src))), Err(Error::Busy))
        })
        .unwrap();
    assert_eq!(stages, [Stage::Checking, Stage::Cloning, Stage::Validating]);
    assert!(dst.join(".git/shallow").exists());
    assert_eq!(std::fs::read(dst.join("a")).unwrap(), b"second");
    assert_eq!(
        run(request(&f, "Clone", clone(src))),
        Err(Error::Destination)
    );
    for url in [
        "https://user:secret@example.org/a",
        "ext::bad",
        "--help",
        "ssh://-bad/path",
        "https://example.org/x?token=secret",
    ] {
        assert_eq!(run(request(&f, "reject", clone(url))), Err(Error::Source));
    }
    let token = Cancel::default();
    assert_eq!(
        request(&f, "Cancel", clone(src)).run(&token, |s| if s == Stage::Checking {
            token.cancel()
        }),
        Err(Error::Cancelled)
    );
    assert!(!f.temp.path().join("Cancel").exists());
    let token = Cancel::default();
    assert_eq!(
        request(&f, "Interrupted", clone(src)).run(&token, |s| if s == Stage::Cloning {
            token.cancel()
        }),
        Err(Error::Cancelled)
    );
    assert!(f.temp.path().join("Interrupted").is_dir());
    let bad = Operation::Clone(CloneOptions {
        source: src.into(),
        branch: "missing".into(),
        shallow: false,
    });
    assert_eq!(run(request(&f, "missing", bad)), Err(Error::CloneFailed));
}
