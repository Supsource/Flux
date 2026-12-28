mod support;
use flux_git::*;
use std::{fs, path::Path, time::Duration};
use support::Fixture;
fn open(p: &Path) -> Repository {
    Repository::open(p, &Cancel::default()).unwrap()
}
fn status(f: &Fixture) -> Status {
    open(&f.root)
        .status(Options::default(), &Cancel::default())
        .unwrap()
}
fn metadata(f: &Fixture) -> Metadata {
    open(&f.root).metadata(&Cancel::default()).unwrap()
}

#[test]
fn discovery() {
    let f = Fixture::new();
    let c = Cancel::default();
    f.write("one/two/name", "text");
    for p in ["", "one", "one/two/name"] {
        let r = open(&f.root.join(p));
        assert_eq!(r.location().root, f.root);
        assert_eq!(r.location().kind, Kind::WorkingTree);
        let s = r.snapshot(2, Options::default(), &c).unwrap();
        assert_eq!(s.metadata.head, Head::Unborn(Branch(b"main".to_vec())));
        assert_eq!(s.status.unwrap().summary.untracked, 1);
        assert!(s.metadata.remotes.is_empty());
    }
    assert_eq!(discover(f.temp.path(), &c), Err(Error::NotRepository));
    assert!(matches!(
        discover(&f.root.join("absent"), &c),
        Err(Error::Io(_))
    ));
    f.write("one/.git", "bad");
    assert!(Repository::open(f.root.join("one"), &c).is_err());
    f.git(&["init", "--bare", "-q", "bare"]);
    let bare = open(&f.root.join("bare"));
    assert_eq!(bare.location().kind, Kind::Bare);
    assert!(
        bare.snapshot(1, Options::default(), &c)
            .unwrap()
            .status
            .is_none()
    );
}
#[test]
fn refs_and_head() {
    let f = Fixture::new();
    f.write("a", "hello");
    f.commit();
    for name in ["origin", "backup"] {
        f.git(&["remote", "add", name, "https://example.invalid/private"]);
    }
    f.git(&["tag", "v1"]);
    f.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    f.git(&["branch", "--set-upstream-to=origin/main"]);
    let m = metadata(&f);
    assert_eq!(m.remotes.len(), 2);
    assert_eq!(m.upstream.unwrap().remote.name, b"origin");
    assert_eq!(m.head.commit().unwrap().summary, b"Initial snapshot");
    assert_eq!(
        m.head.commit().unwrap().id.0.as_bytes(),
        f.git(&["rev-parse", "HEAD"]).trim_ascii()
    );
    for kind in [RefKind::Local, RefKind::Tag, RefKind::Remote] {
        assert!(m.references.iter().any(|r| r.kind == kind))
    }
    f.git(&["checkout", "--detach", "-q"]);
    assert!(matches!(metadata(&f).head, Head::Detached(_)));
    f.write(".git/MERGE_HEAD", f.git(&["rev-parse", "HEAD"]));
    assert_eq!(metadata(&f).operation, Some(Operation::Merge));
}
#[test]
fn linked() {
    let f = Fixture::new();
    f.write("a", "hello");
    f.commit();
    f.git(&["worktree", "add", "-qb", "topic", "../linked"]);
    let linked = open(&f.root.parent().unwrap().join("linked"));
    let main = open(&f.root);
    assert_eq!(linked.location().kind, Kind::Linked);
    assert_ne!(linked.location().id, main.location().id);
    assert_eq!(linked.location().common_dir, main.location().common_dir);
    assert_eq!(
        linked
            .metadata(&Cancel::default())
            .unwrap()
            .head
            .branch()
            .unwrap()
            .0,
        b"topic"
    );
}
#[test]
fn submodule() {
    let child = Fixture::new();
    child.write("a", "hello");
    child.commit();
    let f = Fixture::new();
    f.git(&[
        "submodule",
        "add",
        "-q",
        child.root.to_str().unwrap(),
        "lib",
    ]);
    f.commit();
    assert_eq!(open(&f.root.join("lib")).location().kind, Kind::Submodule);
    f.write("lib/a", "dirty contents");
    f.write("lib/new", "new");
    let dir = f.root.join("lib");
    let before = fs::metadata(&dir).unwrap().modified().unwrap();
    let s = status(&f);
    assert_eq!(before, fs::metadata(dir).unwrap().modified().unwrap());
    assert_eq!(s.summary.unstaged, 1);
    assert!(s.files.unwrap()[0].submodule.unwrap().tracked);
    let result = comparison(&f, "lib");
    assert!(matches!(result.body, diff::Body::Submodule));
    assert_eq!(result.files[0].id, result.files[1].id);
}
#[test]
fn status_and_integrity() {
    let f = Fixture::new();
    for name in ["a", "delete", "rename", "binary", "both"] {
        f.write(name, name)
    }
    f.write(".gitignore", "*.ignore\n");
    f.commit();
    assert!(status(&f).summary.clean());
    f.write("both", "stage");
    f.write("new file", "");
    f.git(&["add", "both", "new file"]);
    f.git(&["mv", "rename", "renamed"]);
    f.write("both", "second modification");
    f.write("binary", [0, 1, 2, 3]);
    f.write("a", "modified");
    fs::remove_file(f.root.join("delete")).unwrap();
    f.write("x.ignore", "hidden");
    f.write("δ folder/日本語", "text");
    #[cfg(unix)]
    {
        #[cfg(not(target_os = "macos"))]
        use std::os::unix::ffi::OsStrExt;
        f.write("tab\tand\nline", "text");
        #[cfg(not(target_os = "macos"))]
        f.write(std::ffi::OsStr::from_bytes(b"raw\xff"), "test");
        std::os::unix::fs::symlink("a", f.root.join("symlink")).unwrap();
    }
    let read = || {
        [
            "a",
            "binary",
            "both",
            ".git/index",
            ".git/config",
            ".git/HEAD",
            ".git/refs/heads/main",
        ]
        .map(|p| fs::read(f.root.join(p)).unwrap())
    };
    let before = read();
    let s = status(&f);
    let rows = s.files.unwrap();
    assert_eq!(read(), before);
    let code = |c| match c {
        Change::Added => b'A',
        Change::Deleted => b'D',
        Change::Modified => b'M',
        Change::Renamed => b'R',
        Change::Clean => b' ',
        _ => b'?',
    };
    let mut actual = Vec::new();
    for row in rows {
        let xy = if row.worktree == Change::Untracked {
            *b"??"
        } else {
            [code(row.index), code(row.worktree)]
        };
        let mut record = xy.to_vec();
        record.push(b' ');
        record.extend(row.path.as_os_str().as_encoded_bytes());
        if let Some(from) = row.original {
            record.push(0);
            record.extend(from.as_os_str().as_encoded_bytes())
        }
        actual.push(record)
    }
    let raw = f.git(&["status", "--porcelain=v1", "-z", "-uall", "--renames"]);
    let mut records = raw.split(|b| *b == 0).filter(|s| !s.is_empty());
    let mut expected = Vec::new();
    while let Some(rec) = records.next() {
        let mut record = rec.to_vec();
        if rec[0] == b'R' {
            record.push(0);
            record.extend(records.next().unwrap())
        }
        expected.push(record)
    }
    expected.sort();
    actual.sort();
    assert_eq!(actual, expected);
    let summary = open(&f.root)
        .status(
            Options {
                summary_only: true,
                ignored: true,
                ..Default::default()
            },
            &Cancel::default(),
        )
        .unwrap();
    assert_eq!(summary.summary.ignored, 1);
    assert!(summary.files.is_none());
    assert_eq!(summary.summary.staged, 3);
    assert_eq!(summary.summary.unstaged, 4);
}
#[test]
fn conflict() {
    let f = Fixture::new();
    f.write("a", "base");
    f.commit();
    f.git(&["checkout", "-qb", "side"]);
    f.write("a", "theirs");
    f.commit();
    f.git(&["checkout", "-q", "main"]);
    f.write("a", "ours");
    f.commit();
    assert!(!f.run(&["merge", "side"]).status.success());
    assert_eq!(status(&f).summary.conflicts, 1);
    assert!(matches!(comparison(&f, "a").body, diff::Body::Conflict));
}
#[test]
fn cancellation_and_cli() {
    let f = Fixture::new();
    let c = Cancel::default();
    let git = cli::Git::discover().unwrap();
    let timeout = Duration::from_secs(5);
    assert!(git.version(&f.root, &c, timeout).unwrap().porcelain_v2());
    assert!(matches!(
        git.check_reference(&f.root, "refs/heads/a b".as_ref(), &c, timeout),
        Err(Error::Command(_))
    ));
    assert_eq!(
        git.version(&f.root, &c, Duration::ZERO),
        Err(Error::Timeout)
    );
    let r = open(&f.root);
    c.cancel();
    assert!(matches!(
        Repository::open(&f.root, &c),
        Err(Error::Cancelled)
    ));
    assert_eq!(
        r.status(Options::default(), &c).unwrap_err(),
        Error::Cancelled
    );
    assert_eq!(git.version(&f.root, &c, timeout), Err(Error::Cancelled));
}

#[test]
fn external_changes_and_monitor_lifetime() {
    let f = Fixture::new();
    f.write("a", "original");
    f.commit();
    let r = open(&f.root);
    let c = Cancel::default();
    let first = r.snapshot(1, Options::default(), &c).unwrap();
    let mut monitor = Monitor::start(r.location()).unwrap();
    let wait = |m: &mut Monitor| {
        let start = std::time::Instant::now();
        loop {
            if let Some(scope) = m.poll() {
                return scope;
            }
            assert!(start.elapsed() < Duration::from_secs(6));
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    f.write("a", "externally modified");
    assert!(matches!(wait(&mut monitor), Refresh::Files | Refresh::Full));
    let next = r.refresh_files(&first, 2, Options::default(), &c).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first.metadata, &next.metadata));
    assert_eq!(next.status.unwrap().summary.unstaged, 1);
    f.git(&["checkout", "-qb", "external"]);
    assert_eq!(wait(&mut monitor), Refresh::Full);
    assert_eq!(metadata(&f).head.branch().unwrap().0, b"external");
    assert!(matches!(
        r.refresh_files(&first, 3, Options::default(), &c),
        Err(Error::Changed)
    ));
    drop(monitor);
    fs::rename(&f.root, f.temp.path().join("moved")).unwrap();
}

#[test]
fn filters_stay_inactive() {
    let f = Fixture::new();
    f.write(".gitattributes", "*.txt filter=local\n");
    f.write("file.txt", "original");
    f.commit();
    f.git(&["config", "filter.local.clean", "echo called > marker; cat"]);
    f.write("file.txt", "modified contents");
    assert_eq!(status(&f).summary.unstaged, 1);
    assert!(!f.root.join("marker").exists());
}

#[cfg(unix)]
#[test]
fn tracked_symlink_type_and_mode() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let f = Fixture::new();
    f.write("script", "contents");
    f.write("link", "contents");
    f.git(&["config", "core.filemode", "true"]);
    f.commit();
    fs::set_permissions(f.root.join("script"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_file(f.root.join("link")).unwrap();
    symlink("script", f.root.join("link")).unwrap();
    let files = status(&f).files.unwrap();
    assert_eq!(files[0].worktree, Change::Type);
    assert_eq!(files[1].worktree, Change::Modified);
}

#[test]
fn staged_copy_option() {
    let f = Fixture::new();
    f.write("src", "original content\n");
    f.commit();
    f.write("dest", "original content\n");
    f.git(&["add", "dest"]);
    let s = open(&f.root)
        .status(
            Options {
                rewrites: Rewrites::RenamesAndCopies,
                ..Default::default()
            },
            &Cancel::default(),
        )
        .unwrap();
    let rows = s.files.unwrap();
    assert_eq!(rows[0].index, Change::Copied);
    assert_eq!(rows[0].original.as_deref(), Some(Path::new("src")));
    let r = open(&f.root);
    let c = Cancel::default();
    let s = r
        .snapshot(
            1,
            Options {
                rewrites: Rewrites::RenamesAndCopies,
                ..Default::default()
            },
            &c,
        )
        .unwrap();
    let d = r
        .compare(
            &s,
            diff::Request::new(&s, "dest".into(), diff::Comparison::Staged, false),
            &c,
        )
        .unwrap();
    assert_eq!(d.files[0].path, Path::new("src"));
    assert_eq!(d.files[0].id, d.files[1].id);
}

#[test]
fn sha256_repository() {
    let mut f = Fixture::new();
    f.git(&["init", "-q", "--object-format=sha256", "hash"]);
    f.root.push("hash");
    f.write("a", "first");
    f.commit();
    assert_eq!(metadata(&f).head.commit().unwrap().id.0.len(), 64);
    assert!(status(&f).summary.clean());
}

#[test]
fn inspection_does_not_create_transient_entries() {
    let f = Fixture::new();
    f.write("tracked", "contents");
    f.commit();
    let stamp =
        || ["", ".git"].map(|dir| fs::metadata(f.root.join(dir)).unwrap().modified().unwrap());
    let before = stamp();
    let r = open(&f.root);
    r.snapshot(1, Options::default(), &Cancel::default())
        .unwrap();
    assert_eq!(stamp(), before);
}

fn comparison(f: &Fixture, name: &str) -> diff::ComparisonResult {
    let r = open(&f.root);
    let c = Cancel::default();
    let snap = r.snapshot(2, Options::default(), &c).unwrap();
    r.compare(
        &snap,
        diff::Request::new(&snap, name.into(), diff::Comparison::Combined, false),
        &c,
    )
    .unwrap()
}
