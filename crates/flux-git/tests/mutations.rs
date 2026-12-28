mod support;
use flux_git::{Cancel, Repository, Snapshot, diff::*, mutation::Direction::*, mutation::*};
use std::{fs, path::Path, sync::Arc};
use support::Fixture;
fn snap(f: &Fixture) -> Arc<Snapshot> {
    let c = Cancel::default();
    Arc::new(
        Repository::open(&f.root, &c)
            .unwrap()
            .snapshot(1, Default::default(), &c)
            .unwrap(),
    )
}
fn plan(f: &Fixture, d: Direction, p: &[&str]) -> Files {
    Files::prepare(
        snap(f),
        d,
        p.iter().map(Into::into).collect(),
        None,
        &Cancel::default(),
    )
    .unwrap()
}
fn run(f: &Fixture, d: Direction, p: &[&str]) {
    plan(f, d, p).execute(&Cancel::default()).result.unwrap();
}
#[test]
fn batch_and_unborn() {
    let f = Fixture::new();
    let paths = ["-u", "a space", "ø", "folder/foo"];
    for p in paths {
        f.write(p, p)
    }
    run(&f, Stage, &paths);
    let staged = f.git(&["ls-files", "-s", "-z"]);
    run(&f, Unstage, &paths);
    assert!(f.git(&["ls-files"]).is_empty());
    f.git(&["add", "-A"]);
    assert_eq!(staged, f.git(&["ls-files", "-s", "-z"]));
    f.commit();
    f.write("-u", "changed");
    fs::remove_file(f.root.join("ø")).unwrap();
    run(&f, Stage, &["-u", "ø"]);
    f.write("-u", "third");
    assert_eq!(f.git(&["show", ":-u"]), b"changed");
    run(&f, Unstage, &["-u", "ø"]);
    assert_eq!(fs::read(f.root.join("-u")).unwrap(), b"third");
    assert_eq!(staged, f.git(&["ls-files", "-s", "-z"]));
    f.git(&["mv", "a space", "other"]);
    run(&f, Unstage, &["other"]);
    assert_eq!(staged, f.git(&["ls-files", "-s", "-z"]));
}
#[test]
fn stale_and_policy() {
    let f = Fixture::new();
    f.write("a", "first");
    let c = Cancel::default();
    let p = plan(&f, Stage, &["a"]);
    f.write("a", "next");
    assert_eq!(p.execute(&c).result.unwrap_err(), Failure::Stale);
    f.write(".gitignore", "a\n");
    assert!(Files::prepare(snap(&f), Stage, vec!["a".into()], None, &c).is_err());
    f.write(".gitignore", "");
    f.write(".gitattributes", "a filter=local\n");
    f.git(&["config", "filter.local.clean", "touch marker"]);
    assert_eq!(
        plan(&f, Stage, &["a"]).execute(&c).result.unwrap_err(),
        Failure::Conversion
    );
    assert!(!f.root.join("marker").exists());
    f.write(".gitattributes", "a text eol=lf\n");
    f.write("a", "a\r\n");
    run(&f, Stage, &["a"]);
    assert_eq!(f.git(&["show", ":a"]), b"a\n");
}
#[test]
fn locks_and_head() {
    let f = Fixture::new();
    f.write("a", "1");
    f.commit();
    f.write("a", "2");
    let p = plan(&f, Stage, &["a"]);
    let c = Cancel::default();
    f.git(&["checkout", "-qb", "other"]);
    assert_eq!(p.execute(&c).result.unwrap_err(), Failure::Stale);
    let l = f.root.join(".git/index.lock");
    fs::write(&l, "other").unwrap();
    assert_eq!(
        plan(&f, Stage, &["a"]).execute(&c).result.unwrap_err(),
        Failure::IndexLock
    );
    assert_eq!(fs::read(l).unwrap(), b"other");
}

fn partial(f: &Fixture, mode: Comparison, lines: &[(usize, usize)]) -> Partial {
    let c = Cancel::default();
    let s = snap(f);
    let r = Repository::open(&f.root, &c).unwrap();
    let d = r
        .compare(&s, Request::new(&s, Path::new("a").into(), mode, false), &c)
        .unwrap();
    Partial::prepare(s, &d, lines.iter().copied().collect(), &c).unwrap()
}
#[test]
fn exact_lines() {
    let f = Fixture::new();
    let c = Cancel::default();
    let initial = "before\r\nold\r\ndrop\r\nend";
    let after = "before\r\n🌵\r\nadd\r\nend\n";
    f.write("a", initial);
    f.commit();
    f.write("a", after);
    partial(&f, Comparison::Unstaged, &[(0, 1), (1, 1)])
        .execute(&c)
        .result
        .unwrap();
    assert_eq!(
        f.git(&["show", ":a"]),
        "before\r\n🌵\r\ndrop\r\nend".as_bytes()
    );
    partial(&f, Comparison::Staged, &[(1, 1)])
        .execute(&c)
        .result
        .unwrap();
    assert_eq!(f.git(&["show", ":a"]), b"before\r\ndrop\r\nend");
    partial(&f, Comparison::Staged, &[(0, 1)])
        .execute(&c)
        .result
        .unwrap();
    assert_eq!(f.git(&["show", ":a"]), initial.as_bytes());
    assert_eq!(fs::read(f.root.join("a")).unwrap(), after.as_bytes());
    let p = partial(&f, Comparison::Unstaged, &[(0, 1), (0, 2), (1, 1), (1, 2)]);
    f.write("a", "external");
    assert_eq!(p.execute(&c).result.unwrap_err(), Failure::Stale);
}
#[test]
fn partial_add() {
    let f = Fixture::new();
    f.write("a", "first\nmiddle\nlast");
    partial(&f, Comparison::Unstaged, &[(1, 0), (1, 2)])
        .execute(&Cancel::default())
        .result
        .unwrap();
    assert_eq!(f.git(&["show", ":a"]), b"first\nlast");
    partial(&f, Comparison::Staged, &[(1, 0), (1, 1)])
        .execute(&Cancel::default())
        .result
        .unwrap();
    assert!(f.git(&["ls-files"]).is_empty());
}

fn identity(f: &Fixture) {
    configure(
        &snap(f),
        Person {
            name: "Taylor".into(),
            email: "local@example.invalid".into(),
        },
        &Cancel::default(),
    )
    .result
    .unwrap();
}
fn commit(f: &Fixture, msg: &str, amend: bool) -> CommitPlan {
    let s = snap(f);
    let i = CommitInfo::read(&s, &Cancel::default()).unwrap();
    CommitPlan::new(s, i, msg, "Body 🌵\n\nMore", amend).unwrap()
}
#[test]
fn commits() {
    let f = Fixture::new();
    let c = Cancel::default();
    identity(&f);
    f.write("a", "staged");
    run(&f, Stage, &["a"]);
    f.write("a", "unstaged");
    let Effect::Commit(id) = commit(&f, "First", false).execute(&c).result.unwrap() else {
        panic!()
    };
    assert_eq!(
        f.git(&["rev-parse", "HEAD"]),
        format!("{}\n", id.0).as_bytes()
    );
    assert_eq!(f.git(&["show", "HEAD:a"]), b"staged");
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"unstaged");
    assert_eq!(
        f.git(&["log", "-1", "--format=%an %ae"]),
        b"Taylor local@example.invalid\n"
    );
    let old = f.git(&["log", "-1", "--format=%an %ae %at"]);
    f.git(&["config", "user.name", "New name"]);
    commit(&f, "Amended", true).execute(&c).result.unwrap();
    assert_eq!(old, f.git(&["log", "-1", "--format=%an %ae %at"]));
    assert!(
        String::from_utf8(f.git(&["log", "-1", "--format=%B"]))
            .unwrap()
            .starts_with("Amended\n\nBody 🌵\n\nMore")
    );
    run(&f, Stage, &["a"]);
    commit(&f, "Second", false).execute(&c).result.unwrap();
    assert_eq!(f.git(&["rev-list", "--count", "HEAD"]), b"2\n");
    f.git(&["checkout", "--detach", "-q"]);
    f.write("a", "detached");
    run(&f, Stage, &["a"]);
    commit(&f, "Detached", false).execute(&c).result.unwrap();
    assert_eq!(f.git(&["rev-list", "--count", "main"]), b"2\n");
}
#[test]
fn protected_commits() {
    let f = Fixture::new();
    identity(&f);
    f.write("a", "1");
    f.commit();
    f.write("a", "2");
    run(&f, Stage, &["a"]);
    let c = Cancel::default();
    let old = f.git(&["rev-parse", "HEAD"]);
    let plan = commit(&f, "Stale", false);
    f.write("a", "3");
    f.git(&["add", "a"]);
    assert_eq!(plan.execute(&c).result.unwrap_err(), Failure::Stale);
    let lock = f.root.join(".git/refs/heads/main.lock");
    fs::write(&lock, b"foreign").unwrap();
    assert_eq!(
        commit(&f, "Locked", false).execute(&c).result.unwrap_err(),
        Failure::RefLock
    );
    assert_eq!(fs::read(&lock).unwrap(), b"foreign");
    fs::remove_file(lock).unwrap();
    f.git(&["config", "commit.gpgSign", "true"]);
    assert_eq!(
        CommitInfo::read(&snap(&f), &c).unwrap().policy,
        Some(Failure::Signing)
    );
    f.git(&["config", "commit.gpgSign", "false"]);
    f.write(".git/hooks/pre-commit", "touch marker");
    assert_eq!(
        CommitInfo::read(&snap(&f), &c).unwrap().policy,
        Some(Failure::Hooks)
    );
    assert_eq!(old, f.git(&["rev-parse", "HEAD"]));
    assert!(!f.root.join("marker").exists());
}

#[test]
fn limited_undo_and_shared_tip() {
    let f = Fixture::new();
    identity(&f);
    f.write("a", "base");
    f.commit();
    let base = f.git(&["rev-parse", "HEAD"]);
    f.write("a", "next");
    run(&f, Stage, &["a"]);
    let c = Cancel::default();
    let ticket = commit(&f, "Next", false).execute(&c).undo.unwrap();
    f.write("a", "disk");
    let before = fs::read(f.root.join(".git/index")).unwrap();
    let before_fetch = snap(&f);
    f.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert_eq!(
        ticket
            .clone()
            .execute(&before_fetch, &c)
            .result
            .unwrap_err(),
        Failure::Unsupported
    );
    f.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    ticket.clone().execute(&snap(&f), &c).result.unwrap();
    assert_eq!(f.git(&["rev-parse", "HEAD"]), base);
    assert_eq!(fs::read(f.root.join(".git/index")).unwrap(), before);
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"disk");
    assert!(!ticket.matches(&snap(&f)));
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn restore(f: &Fixture) -> Result<Restoration, Failure> {
    let s = snap(f);
    let c = Cancel::default();
    let d = Repository::open(&f.root, &c)
        .unwrap()
        .compare(
            &s,
            Request::new(&s, "a".into(), Comparison::Unstaged, false),
            &c,
        )
        .unwrap();
    Restoration::prepare(s, &d, f.temp.path().join("recovery"), &c)
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn restores_and_recovers() {
    let f = Fixture::new();
    f.write("a", "committed");
    f.commit();
    f.write("a", "staged");
    run(&f, Stage, &["a"]);
    let c = Cancel::default();
    let store = f.temp.path().join("recovery");
    let path = f.root.join("a");
    let index = fs::read(f.root.join(".git/index")).unwrap();
    f.write("a", "disk");
    let stale = restore(&f).unwrap();
    f.write("a", "different");
    assert_eq!(stale.execute(&c).result.unwrap_err(), Failure::Stale);
    fs::write(&store, b"collision").unwrap();
    assert_eq!(
        restore(&f).unwrap().execute(&c).result.unwrap_err(),
        Failure::Recovery
    );
    assert_eq!(fs::read(&path).unwrap(), b"different");
    fs::remove_file(&store).unwrap();
    restore(&f).unwrap().execute(&c).result.unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"staged");
    let recover = || Restoration::recovery(snap(&f), store.clone(), &c);
    let p = recover().unwrap();
    f.write("a", "later");
    assert_eq!(p.execute(&c).result.unwrap_err(), Failure::Stale);
    assert!(recover().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"later");
    f.write("a", "staged");
    recover().unwrap().execute(&c).result.unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"different");
    fs::remove_file(&path).unwrap();
    restore(&f).unwrap().execute(&c).result.unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"staged");
    recover().unwrap().execute(&c).result.unwrap();
    assert!(!path.exists());
    assert_eq!(index, fs::read(f.root.join(".git/index")).unwrap());
    std::os::unix::fs::symlink("../outside", path).unwrap();
    assert!(restore(&f).is_err());
}

#[test]
fn linked_index_isolation_and_operation_guard() {
    let f = Fixture::new();
    f.write("a", "original");
    f.commit();
    let other = f.temp.path().join("linked");
    f.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "linked",
        other.to_str().unwrap(),
    ]);
    let before = fs::read(f.root.join(".git/index")).unwrap();
    fs::write(other.join("a"), "linked edit").unwrap();
    let c = Cancel::default();
    let r = Repository::open(&other, &c).unwrap();
    let s = Arc::new(r.snapshot(1, Default::default(), &c).unwrap());
    Files::prepare(s, Stage, vec!["a".into()], None, &c)
        .unwrap()
        .execute(&c)
        .result
        .unwrap();
    assert_eq!(before, fs::read(f.root.join(".git/index")).unwrap());
    assert_eq!(
        f.git(&["-C", other.to_str().unwrap(), "show", ":a"]),
        b"linked edit"
    );
    f.write("a", "edit");
    let pending = plan(&f, Stage, &["a"]);
    f.write(".git/MERGE_HEAD", f.git(&["rev-parse", "HEAD"]));
    assert_eq!(pending.execute(&c).result.unwrap_err(), Failure::Operation);
    assert_eq!(before, fs::read(f.root.join(".git/index")).unwrap());
}
#[cfg(unix)]
#[test]
fn modes_and_symlink_match_git() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let f = Fixture::new();
    f.write("run", "program");
    fs::set_permissions(f.root.join("run"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink("run", f.root.join("link")).unwrap();
    run(&f, Stage, &["run", "link"]);
    let rows = f.git(&["ls-files", "-s", "-z"]);
    run(&f, Unstage, &["run", "link"]);
    f.git(&["add", "-A"]);
    assert_eq!(rows, f.git(&["ls-files", "-s", "-z"]));
}

#[test]
fn explicit_conversion_parity() {
    let f = Fixture::new();
    f.write("keep", "base\n");
    f.commit();
    f.write("keep", "staged\n");
    f.git(&["add", "keep"]);
    f.write("keep", "later\n");
    f.git(&["config", "core.safecrlf", "false"]);
    for (crlf, attr) in [
        ("input", "text"),
        ("true", "text eol=lf"),
        ("true", "text eol=crlf"),
        ("true", "-text eol=lf"),
        ("input", "binary"),
        ("false", "text eol=crlf"),
    ] {
        f.git(&["config", "core.autocrlf", crlf]);
        f.write(".gitattributes", format!("a {attr}\n"));
        f.write("a", b"a\r\nb\nc\r\nd");
        run(&f, Stage, &["a"]);
        let ours = f.git(&["ls-files", "-s", "-z"]);
        run(&f, Unstage, &["a"]);
        f.git(&["add", "a"]);
        assert_eq!(ours, f.git(&["ls-files", "-s", "-z"]), "{crlf} {attr}");
        f.git(&["restore", "--staged", "a"]);
        assert_eq!(fs::read(f.root.join("keep")).unwrap(), b"later\n");
    }
}
#[cfg(unix)]
#[test]
fn byte_paths_and_replacement_parent() {
    use std::os::unix::{ffi::OsStringExt, fs::symlink};
    let f = Fixture::new();
    // APFS refuses ill-formed UTF-8 filenames. Linux can exercise those bytes on disk.
    let bytes: &[u8] = if cfg!(target_os = "macos") {
        "file-λ".as_bytes()
    } else {
        b"file-\xff"
    };
    let mut expected = bytes.to_vec();
    expected.push(0);
    let name = std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()));
    f.write(&name, "native");
    let c = Cancel::default();
    Files::prepare(snap(&f), Stage, vec![name], None, &c)
        .unwrap()
        .execute(&c)
        .result
        .unwrap();
    assert_eq!(f.git(&["ls-files", "-z"]), expected);
    f.write("folder/a", "text");
    let pending = plan(&f, Stage, &["folder/a"]);
    fs::rename(f.root.join("folder"), f.root.join("moved")).unwrap();
    symlink("moved", f.root.join("folder")).unwrap();
    assert!(pending.execute(&c).result.is_err());
    assert_eq!(f.git(&["ls-files", "-z"]), expected);
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn corrupt_recovery_preserved() {
    let f = Fixture::new();
    f.write("a", "old");
    f.commit();
    f.write("a", "precious");
    let c = Cancel::default();
    restore(&f).unwrap().execute(&c).result.unwrap();
    let root = f.temp.path().join("recovery");
    let slot = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
    fs::write(&slot, b"damaged").unwrap();
    assert!(Restoration::recovery(snap(&f), root, &c).is_err());
    f.write("a", "later");
    assert_eq!(
        restore(&f).unwrap().execute(&c).result.unwrap_err(),
        Failure::Recovery
    );
    assert_eq!(fs::read(slot).unwrap(), b"damaged");
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"later");
}

#[test]
fn local_identity_review_expires() {
    let f = Fixture::new();
    identity(&f);
    let s = snap(&f);
    let c = Cancel::default();
    let info = CommitInfo::read(&s, &c).unwrap();
    f.git(&["config", "user.name", "Changed elsewhere"]);
    assert_eq!(
        info.configure(
            &s,
            Person {
                name: "Old proposal".into(),
                email: "local@example.invalid".into()
            },
            &c
        )
        .result
        .unwrap_err(),
        Failure::Stale
    );
    assert_eq!(
        f.git(&["config", "--local", "user.name"]),
        b"Changed elsewhere\n"
    );
}
#[test]
fn sha256_index_and_root_commit() {
    let mut f = Fixture::new();
    f.git(&["init", "--object-format=sha256", "-b", "main", "sha"]);
    f.root.push("sha");
    f.git(&["config", "core.autocrlf", "false"]);
    identity(&f);
    f.write("item", "sha256");
    run(&f, Stage, &["item"]);
    run(&f, Unstage, &["item"]);
    assert!(f.git(&["ls-files"]).is_empty());
    run(&f, Stage, &["item"]);
    commit(&f, "first", false)
        .execute(&Cancel::default())
        .result
        .unwrap();
    assert_eq!(f.git(&["show", "HEAD:item"]), b"sha256");
    assert_eq!(f.git(&["rev-parse", "HEAD"]).len(), 65);
}

#[test]
fn index_hook_is_neither_run_nor_silently_skipped() {
    let f = Fixture::new();
    f.write("a", "one");
    f.write(".git/hooks/post-index-change", "touch marker");
    assert_eq!(
        plan(&f, Stage, &["a"])
            .execute(&Cancel::default())
            .result
            .unwrap_err(),
        Failure::Hooks
    );
    assert!(!f.root.join("marker").exists());
    assert!(f.git(&["ls-files"]).is_empty());
}

#[test]
fn split_index_refused_without_rewriting() {
    let f = Fixture::new();
    f.write("a", "old");
    f.commit();
    f.git(&["update-index", "--split-index"]);
    let index = fs::read(f.root.join(".git/index")).unwrap();
    f.write("a", "new");
    let result = plan(&f, Stage, &["a"]).execute(&Cancel::default()).result;
    assert_eq!(result.unwrap_err(), Failure::Unsupported);
    assert_eq!(fs::read(f.root.join(".git/index")).unwrap(), index);
    assert_eq!(f.git(&["show", ":a"]), b"old");
}
