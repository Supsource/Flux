mod support;
use flux_git::{Cancel, Repository, branches::*};
use support::Fixture;
fn catalog(f: &Fixture) -> Catalog {
    let c = Cancel::default();
    let r = Repository::open(&f.root, &c).unwrap();
    Catalog::inspect(r.snapshot(1, Default::default(), &c).unwrap().into(), &c).unwrap()
}
#[test]
fn names_and_worktrees() {
    let f = Fixture::new();
    assert!(catalog(&f).entries().is_empty());
    f.write("a", "a");
    f.commit();
    f.git(&["worktree", "add", "-b", "topic/ui", "../peer"]);
    f.git(&["tag", "-a", "v1", "-m", "release"]);
    let b = catalog(&f);
    assert_eq!(b.search("tpui", Filter::Occupied).len(), 1);
    assert!(b.search("feat", Filter::All).is_empty());
    assert!(!b.search("initial snapshot", Filter::All).is_empty());
    assert_eq!(b.head().unwrap().name(), "main");
    assert_eq!(b.get("refs/tags/v1").unwrap().tip, b.head().unwrap().tip);
    for n in [
        "-d",
        "HEAD",
        "refs/tags/x",
        "a..b",
        "a@{b",
        "a:b",
        "bad name",
        "x.lock",
        "topic",
        "TOPIC/UI",
        "main/sub",
    ] {
        assert!(b.valid_name(n).is_err())
    }
    assert!(b.valid_name("fix/β").is_ok())
}
fn repo() -> Fixture {
    let f = Fixture::new();
    f.write("a", "one");
    f.commit();
    f
}
#[test]
fn lifecycle() {
    let f = repo();
    let c = &Cancel::default();
    catalog(&f)
        .apply(
            "refs/heads/main",
            Edit::Create {
                name: "topic".into(),
                switch: true,
                track: false,
            },
            c,
        )
        .unwrap();
    catalog(&f)
        .apply("refs/heads/topic", Edit::Rename("feature/ui".into()), c)
        .unwrap();
    assert_eq!(f.git(&["branch", "--show-current"]), b"feature/ui\n");
    catalog(&f)
        .apply("refs/heads/main", Edit::Switch, c)
        .unwrap();
    catalog(&f)
        .apply("refs/heads/feature/ui", Edit::Delete, c)
        .unwrap();
    assert!(catalog(&f).get("refs/heads/feature/ui").is_none());
    catalog(&f)
        .apply("refs/heads/main", Edit::Detach, c)
        .unwrap();
    assert!(f.git(&["branch", "--show-current"]).is_empty());
    catalog(&f)
        .apply(
            "HEAD",
            Edit::Create {
                name: "saved".into(),
                switch: true,
                track: false,
            },
            c,
        )
        .unwrap();
}
#[test]
fn restrictions() {
    let f = repo();
    let c = &Cancel::default();
    f.git(&["switch", "-c", "peer"]);
    f.write("a", "two");
    f.commit();
    f.git(&["switch", "main"]);
    let r = "refs/heads/peer";
    assert_eq!(catalog(&f).apply(r, Edit::Delete, c), Err(Issue::Unmerged));
    let old = catalog(&f);
    f.git(&["branch", "another"]);
    assert!(old.apply(r, Edit::Switch, c).is_err());
    f.write("a", "staged");
    f.git(&["add", "a"]);
    f.write("a", "unstaged");
    f.write("new", "untracked");
    let index = f.git(&["ls-files", "--stage"]);
    assert_eq!(catalog(&f).apply(r, Edit::Switch, c), Err(Issue::Dirty));
    assert_eq!(index, f.git(&["ls-files", "--stage"]));
    assert_eq!(std::fs::read(f.root.join("a")).unwrap(), b"unstaged");
    assert_eq!(
        catalog(&f).apply(
            r,
            Edit::Create {
                name: "kept".into(),
                switch: true,
                track: false
            },
            c
        ),
        Err(Issue::Partial)
    );
    assert!(catalog(&f).get("refs/heads/kept").is_some());
    f.git(&["worktree", "add", "../other", "peer"]);
    assert_eq!(
        catalog(&f).apply(r, Edit::Rename("no".into()), c),
        Err(Issue::Occupied)
    );
}
fn diverged() -> Fixture {
    let f = repo();
    f.git(&["switch", "-c", "other"]);
    f.write("b", "feature\n");
    f.commit();
    f.git(&["switch", "main"]);
    f.write("a", "updated\n");
    f.commit();
    f
}
#[test]
fn comparisons() {
    let f = diverged();
    let b = std::sync::Arc::new(catalog(&f));
    let c = &Cancel::default();
    let left = "refs/heads/main";
    let right = "refs/heads/other";
    for relative in [false, true] {
        let v = b.compare(left, right, relative, c).unwrap();
        assert_eq!(v.relationship.label(), "Diverged");
        assert_eq!(v.commits.len(), 2);
        assert_eq!(
            v.relationship.bases[0].as_bytes(),
            f.git(&["merge-base", "main", "other"]).trim_ascii()
        );
        let expected = f.git(&[
            "diff",
            "--name-only",
            if relative {
                "main...other"
            } else {
                "main..other"
            },
        ]);
        assert_eq!(expected.iter().filter(|v| **v == 10).count(), v.files.len());
        assert!(matches!(
            v.file(0, false, c).unwrap().body,
            flux_git::diff::Body::Text(_)
        ));
    }
}
#[test]
fn advance_and_stale() {
    let f = repo();
    let c = &Cancel::default();
    f.git(&["switch", "-c", "next"]);
    f.write("a", "advance");
    f.commit();
    f.git(&["switch", "main"]);
    let b = catalog(&f);
    let p = b.preview("refs/heads/next", c).unwrap();
    assert_eq!(p.strategy(), Strategy::FastForward);
    f.write("unexpected", "data");
    assert!(b.merge(&p, "", c).is_err());
    std::fs::remove_file(f.root.join("unexpected")).unwrap();
    b.merge(&p, "", c).unwrap();
    assert_eq!(f.git(&["rev-parse", "HEAD"]), f.git(&["rev-parse", "next"]));
    assert_eq!(
        catalog(&f)
            .preview("refs/heads/next", c)
            .unwrap()
            .strategy(),
        Strategy::Current
    );
}
#[test]
fn three_way() {
    let f = diverged();
    let c = &Cancel::default();
    f.git(&["config", "user.name", "Flux QA"]);
    f.git(&["config", "user.email", "qa@example.invalid"]);
    let b = catalog(&f);
    let before = f.git(&["count-objects", "-v"]);
    let p = b.preview("refs/heads/other", c).unwrap();
    assert_eq!(before, f.git(&["count-objects", "-v"]));
    assert_eq!(p.strategy(), Strategy::ThreeWay);
    assert_eq!(
        p.tree().as_bytes(),
        f.git(&["merge-tree", "--write-tree", "main", "other"])
            .trim_ascii()
    );
    assert!(b.merge(&p, " ", c).is_err());
    b.merge(&p, "Combine work", c).unwrap();
    assert_eq!(
        f.git(&["log", "-1", "--format=%P%n%T%n%s"]),
        format!(
            "{} {}\n{}\nCombine work\n",
            p.relationship().left,
            p.relationship().right,
            p.tree()
        )
        .as_bytes()
    );
    assert!(f.git(&["status", "--porcelain"]).is_empty());
}
#[test]
fn conflict() {
    let f = diverged();
    f.git(&["switch", "other"]);
    f.write("a", "competing");
    f.commit();
    f.git(&["switch", "main"]);
    let c = &Cancel::default();
    let b = catalog(&f);
    let p = b.preview("refs/heads/other", c).unwrap();
    assert_eq!(p.strategy(), Strategy::Conflicts);
    assert_eq!(p.paths(), ["a"]);
    assert_eq!(b.merge(&p, "merge", c), Err(Issue::Conflict));
    assert!(!f.root.join(".git/MERGE_HEAD").exists());
    assert!(f.git(&["status", "--porcelain"]).is_empty());
}
#[test]
fn tracking_and_rename() {
    let f = repo();
    let c = &Cancel::default();
    f.git(&[
        "remote",
        "add",
        "team",
        "https://example.invalid/fixture.git",
    ]);
    f.git(&["update-ref", "refs/remotes/team/topic", "HEAD"]);
    let b = catalog(&f);
    b.apply(
        "refs/remotes/team/topic",
        Edit::Create {
            name: "local".into(),
            track: true,
            switch: false,
        },
        c,
    )
    .unwrap();
    catalog(&f)
        .apply("refs/heads/local", Edit::Rename("next".into()), c)
        .unwrap();
    assert_eq!(
        f.git(&["rev-parse", "--symbolic-full-name", "next@{upstream}"]),
        b"refs/remotes/team/topic\n"
    );
    assert_eq!(
        catalog(&f).get("refs/heads/next").unwrap().upstream,
        "refs/remotes/team/topic"
    );
}
#[test]
fn stale_preview_and_hooks() {
    let f = repo();
    f.git(&["switch", "-c", "topic"]);
    f.write("a", "new");
    f.commit();
    f.git(&["switch", "main"]);
    let c = &Cancel::default();
    let b = catalog(&f);
    let source = "refs/heads/topic";
    let p = b.preview(source, c).unwrap();
    let before = f.git(&["rev-parse", "HEAD"]);
    f.git(&["update-ref", source, "HEAD"]);
    assert!(b.merge(&p, "", c).is_err());
    assert_eq!(before, f.git(&["rev-parse", "HEAD"]));
    f.write(".git/hooks/post-checkout", "exit 1");
    assert!(catalog(&f).apply(source, Edit::Switch, c).is_err());
    assert!(catalog(&f).preview(source, c).is_err());
}
#[test]
fn independent_histories_and_multiple_bases() {
    let f = repo();
    let c = &Cancel::default();
    let left = "refs/heads/main";
    let right = "refs/heads/other";
    let commit = |args: &[&str]| String::from_utf8(f.git(args)).unwrap().trim().to_owned();
    let loose = commit(&["commit-tree", "HEAD^{tree}", "-m", "unrelated"]);
    f.git(&["branch", "other", &loose]);
    let b = std::sync::Arc::new(catalog(&f));
    assert!(
        b.compare(left, right, false, c)
            .unwrap()
            .relationship
            .bases
            .is_empty()
    );
    assert!(b.compare(left, right, true, c).is_err());
    let first = commit(&[
        "commit-tree",
        "HEAD^{tree}",
        "-m",
        "one",
        "-p",
        "main",
        "-p",
        "other",
    ]);
    let second = commit(&[
        "commit-tree",
        "HEAD^{tree}",
        "-m",
        "two",
        "-p",
        "other",
        "-p",
        "main",
    ]);
    f.git(&["update-ref", left, &first]);
    f.git(&["update-ref", right, &second]);
    let b = std::sync::Arc::new(catalog(&f));
    assert_eq!(b.relation(left, right, c).unwrap().bases.len(), 2);
    assert!(b.compare(left, right, true, c).is_err());
    assert!(b.preview(right, c).is_err());
}
#[test]
fn ignored_collision_and_locks() {
    let f = repo();
    let c = &Cancel::default();
    f.git(&["switch", "-c", "topic"]);
    f.write("cache", "tracked");
    f.commit();
    f.git(&["switch", "main"]);
    f.write(".git/info/exclude", "cache\n");
    f.write("cache", "ignored");
    let b = catalog(&f);
    let source = "refs/heads/topic";
    assert_eq!(b.apply(source, Edit::Switch, c), Err(Issue::Dirty));
    assert_eq!(std::fs::read(f.root.join("cache")).unwrap(), b"ignored");
    f.write(".git/index.lock", "held");
    assert!(b.apply(source, Edit::Rename("other".into()), c).is_err());
    assert_eq!(
        std::fs::read(f.root.join(".git/index.lock")).unwrap(),
        b"held"
    );
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(Catalog::inspect(b.snapshot().clone(), &cancelled).is_err());
}
