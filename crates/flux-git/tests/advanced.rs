mod support;
use flux_git::{Cancel, Repository, advanced::*, branches::Catalog};
use std::{fs, sync::Arc};
use support::Fixture;
fn repo() -> Fixture {
    let f = Fixture::new();
    f.git(&["config", "user.name", "Tester"]);
    f.git(&["config", "user.email", "t@example.invalid"]);
    f.write("a", "one\n");
    f.commit();
    f
}
fn catalog(f: &Fixture) -> Arc<Catalog> {
    let c = &Cancel::default();
    Arc::new(
        Catalog::inspect(
            Repository::open(&f.root, c)
                .unwrap()
                .snapshot(0, Default::default(), c)
                .unwrap()
                .into(),
            c,
        )
        .unwrap(),
    )
}
fn id(f: &Fixture, r: &str) -> String {
    String::from_utf8(f.git(&["rev-parse", r]))
        .unwrap()
        .trim()
        .into()
}
fn run(f: &Fixture, r: Request) -> String {
    let a = catalog(f);
    let c = &Cancel::default();
    let p = a.prepare(r, c).unwrap();
    a.execute(&p, c).unwrap().tip
}
#[test]
fn stash_roundtrip() {
    let f = repo();
    let c = &Cancel::default();
    f.write("a", "index\n");
    f.git(&["add", "a"]);
    f.write("a", "both\n");
    f.write("new", "extra");
    let old = id(&f, "HEAD");
    let log = fs::read(f.root.join(".git/logs/HEAD")).unwrap();
    run(
        &f,
        Request::Save {
            message: "Review".into(),
            untracked: true,
        },
    );
    assert_eq!(id(&f, "HEAD"), old);
    assert!(f.git(&["status", "--porcelain"]).is_empty());
    let a = catalog(&f);
    let stash = id(&f, "refs/stash");
    assert_eq!(a.movements("refs/stash", c).unwrap().rows[0].id, stash);
    for l in [
        Layer::Staged,
        Layer::Unstaged,
        Layer::Untracked,
        Layer::Combined,
    ] {
        assert_eq!(a.stash_diff(&stash, l, c).unwrap().files.len(), 1)
    }
    run(
        &f,
        Request::Apply {
            id: stash,
            index: true,
            pop: true,
        },
    );
    assert!(f.git(&["stash", "list"]).is_empty());
    assert_eq!(f.git(&["show", ":a"]), b"index\n");
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"both\n");
    assert_eq!(fs::read(f.root.join("new")).unwrap(), b"extra");
    assert_eq!(catalog(&f).records(c).unwrap().len(), 2);
    assert_eq!(log, fs::read(f.root.join(".git/logs/HEAD")).unwrap());
}
#[test]
fn replay_and_resets() {
    let f = repo();
    let base = id(&f, "HEAD");
    f.git(&["checkout", "-qb", "source"]);
    f.write("b", "b");
    f.commit();
    let first = id(&f, "HEAD");
    f.write("c", "c");
    f.commit();
    let second = id(&f, "HEAD");
    f.git(&["checkout", "main"]);
    f.write("d", "d");
    f.commit();
    let start = id(&f, "HEAD");
    let picked = run(&f, Request::Pick(vec![first, second]));
    assert_eq!(id(&f, "HEAD^^"), start);
    assert!(f.root.join("b").exists());
    run(&f, Request::Revert(vec![picked]));
    assert!(!f.root.join("c").exists());
    let index = fs::read(f.root.join(".git/index")).unwrap();
    run(&f, Request::Soft(start.clone()));
    assert_eq!(fs::read(f.root.join(".git/index")).unwrap(), index);
    assert!(
        catalog(&f)
            .prepare(Request::Mixed(base.clone()), &Cancel::default())
            .is_err()
    );
    f.git(&["restore", "--staged", "."]);
    run(&f, Request::Mixed(base.clone()));
    assert_eq!(id(&f, "HEAD"), base);
    assert_eq!(
        id(&f, "HEAD^{tree}"),
        String::from_utf8(f.git(&["write-tree"])).unwrap().trim()
    );
    assert!(f.root.join("d").exists())
}
#[test]
fn stale_and_conflicting() {
    let f = repo();
    let c = &Cancel::default();
    f.write("a", "ours");
    f.commit();
    let a = catalog(&f);
    let p = a.prepare(Request::Revert(vec![id(&f, "HEAD")]), c).unwrap();
    f.write("a", "newer");
    assert!(a.execute(&p, c).is_err());
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"newer");
    f.git(&["stash", "push", "-m", "a"]);
    let s = id(&f, "refs/stash");
    let a = catalog(&f);
    let plan = a.prepare(Request::Drop(s), c).unwrap();
    f.write("a", "later");
    f.git(&["stash", "push"]);
    assert!(a.execute(&plan, c).is_err());
    assert_eq!(
        catalog(&f).movements("refs/stash", c).unwrap().rows.len(),
        2
    );
}
#[test]
fn standard_git_stash_and_lock() {
    let f = repo();
    f.write("a", "external");
    f.git(&["stash", "push"]);
    let key = id(&f, "refs/stash");
    let c = &Cancel::default();
    let a = catalog(&f);
    let request = Request::Apply {
        id: key.clone(),
        index: false,
        pop: false,
    };
    let plan = a.prepare(request.clone(), c).unwrap();
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(a.execute(&plan, &cancelled).is_err());
    f.write(".git/index.lock", "other");
    assert!(a.execute(&plan, c).is_err());
    assert_eq!(fs::read(f.root.join(".git/index.lock")).unwrap(), b"other");
    fs::remove_file(f.root.join(".git/index.lock")).unwrap();
    run(&f, request);
    assert_eq!(id(&f, "refs/stash"), key);
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"external");
    run(&f, Request::Drop(key.clone()));
    assert!(f.git(&["stash", "list"]).is_empty());
    assert_eq!(catalog(&f).records(c).unwrap()[0].saved, key);
}
#[test]
fn sha256_read() {
    let mut f = Fixture::new();
    f.root = f.temp.path().join("wide");
    fs::create_dir(&f.root).unwrap();
    f.git(&["init", "-q", "--object-format=sha256", "-b", "main"]);
    f.write("a", "a");
    f.commit();
    let key = id(&f, "HEAD");
    let a = catalog(&f);
    let c = &Cancel::default();
    let rows = a
        .walk(&Default::default(), c)
        .unwrap()
        .cursor
        .page(12)
        .unwrap();
    assert_eq!(rows[0].id, key);
    assert_eq!(a.jump(&key, c).unwrap(), key);
    assert_eq!(a.detail(&key, c).unwrap().tree, id(&f, "HEAD^{tree}"));
    assert_eq!(a.changes(&key, 0, c).unwrap().files.len(), 1);
    assert!(a.prepare(Request::Revert(vec![key]), c).is_err());
}
#[test]
fn protects_untracked_and_recovery() {
    let f = repo();
    let c = &Cancel::default();
    f.write("only", "payload");
    run(
        &f,
        Request::Save {
            message: "backup".into(),
            untracked: true,
        },
    );
    let stash = id(&f, "refs/stash");
    f.write("only", "different");
    let a = catalog(&f);
    assert!(
        a.prepare(
            Request::Apply {
                id: stash.clone(),
                index: true,
                pop: true
            },
            c
        )
        .is_err()
    );
    assert_eq!(fs::read(f.root.join("only")).unwrap(), b"different");
    let record = a.records(c).unwrap().remove(0);
    let mut fake = record.clone();
    fake.saved = id(&f, "HEAD");
    assert!(a.release_record(&fake, c).is_err());
    a.release_record(&record, c).unwrap();
    assert!(catalog(&f).records(c).unwrap().is_empty());
    assert_eq!(id(&f, "refs/stash"), stash);
}
#[test]
fn overlapping_replay_and_incomplete_reflog() {
    let f = repo();
    let c = &Cancel::default();
    f.git(&["checkout", "-qb", "side"]);
    f.write("a", "theirs");
    f.commit();
    let tip = id(&f, "HEAD");
    f.git(&["checkout", "main"]);
    f.write("a", "ours");
    f.commit();
    let a = catalog(&f);
    let before = id(&f, "HEAD");
    assert!(a.prepare(Request::Pick(vec![tip]), c).is_err());
    assert_eq!(before, id(&f, "HEAD"));
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"ours");
    f.write(".git/logs/HEAD", "incomplete");
    assert!(a.movements("HEAD", c).is_err());
}
#[test]
fn linked_worktree_matches_git_and_keeps_main() {
    let mut f = repo();
    let root = f.root.clone();
    let base = id(&f, "HEAD");
    f.git(&["checkout", "-qb", "topic"]);
    f.write("file", "patch");
    f.commit();
    let source = id(&f, "HEAD");
    f.git(&["checkout", "main"]);
    f.write("main", "untouched");
    f.commit();
    let main = id(&f, "HEAD");
    f.git(&["worktree", "add", "-b", "linked", "../peer", &main]);
    f.git(&["checkout", "-qb", "oracle"]);
    f.git(&["cherry-pick", &source]);
    let picked = id(&f, "HEAD^{tree}");
    f.git(&["revert", "--no-edit", "HEAD"]);
    let reverted = id(&f, "HEAD^{tree}");
    f.git(&["checkout", "main"]);
    f.write("main", "dirty");
    f.root = f.temp.path().canonicalize().unwrap().join("peer");
    let new = run(&f, Request::Pick(vec![source]));
    assert_eq!(id(&f, "HEAD^{tree}"), picked);
    run(&f, Request::Revert(vec![new]));
    assert_eq!(id(&f, "HEAD^{tree}"), reverted);
    assert_eq!(catalog(&f).records(&Cancel::default()).unwrap().len(), 2);
    f.root = root;
    assert_eq!(id(&f, "HEAD"), main);
    assert_ne!(main, base);
    assert_eq!(fs::read(f.root.join("main")).unwrap(), b"dirty");
    assert!(catalog(&f).records(&Cancel::default()).unwrap().is_empty());
}
#[test]
fn interrupted_and_unsupported_state() {
    let f = repo();
    let c = &Cancel::default();
    f.write("a", "new");
    let request = Request::Save {
        message: String::new(),
        untracked: false,
    };
    fs::create_dir(f.root.join(".git/sequencer")).unwrap();
    assert!(catalog(&f).prepare(request.clone(), c).is_err());
    fs::remove_dir(f.root.join(".git/sequencer")).unwrap();
    f.git(&["config", "commit.gpgSign", "true"]);
    assert!(catalog(&f).prepare(request.clone(), c).is_err());
    f.git(&["config", "commit.gpgSign", "false"]);
    f.git(&["rm", "--cached", "-f", "a"]);
    assert!(catalog(&f).prepare(request, c).is_err());
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"new");
}
#[test]
fn pending_anchor_survives_restart() {
    let f = repo();
    let c = &Cancel::default();
    let base = id(&f, "HEAD");
    f.write("b", "b");
    f.commit();
    let old = id(&f, "HEAD");
    run(&f, Request::Soft(base.clone()));
    let a = catalog(&f);
    let record = a.records(c).unwrap().remove(0);
    let pending = record.reference.replace("-complete-", "-pending-");
    f.git(&["update-ref", &pending, &old]);
    f.git(&["update-ref", "-d", &record.reference, &old]);
    let a = catalog(&f);
    let r = a.records(c).unwrap().remove(0);
    assert_eq!(r.outcome, "pending");
    let v = a.observe_record(&r.reference, &r.saved, c).unwrap();
    assert!(v.matches_target);
    assert_eq!(v.head, base);
    assert_eq!(v.index_tree, id(&f, "HEAD@{1}^{tree}"));
    assert!(a.release_record(&r, c).is_err());
    assert_eq!(id(&f, &pending), old);
}
