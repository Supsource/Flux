mod support;
use flux_git::{Cancel, Repository, conflict::*, mutation::Failure};
use std::{fs, path::Path, sync::Arc};
use support::Fixture;
fn conflict() -> Fixture {
    let f = Fixture::new();
    f.git(&["config", "user.name", "Tester"]);
    f.git(&["config", "user.email", "qa@example.invalid"]);
    f.write("a", "before\nbase\nafter\n");
    f.commit();
    f.git(&["checkout", "-qb", "topic"]);
    f.write("a", "before\ntheirs\nafter\n");
    f.commit();
    f.git(&["checkout", "main"]);
    f.write("a", "before\nours\nafter\n");
    f.commit();
    assert_eq!(f.run(&["merge", "topic"]).status.code(), Some(1));
    f
}
fn workspace(f: &Fixture) -> Arc<Workspace> {
    let c = &Cancel::default();
    let s = Repository::open(&f.root, c)
        .unwrap()
        .snapshot(0, Default::default(), c)
        .unwrap();
    Arc::new(Workspace::inspect(s.into(), c).unwrap())
}
#[test]
fn inspect_and_resolve() {
    let f = conflict();
    let c = &Cancel::default();
    let w = workspace(&f);
    let path = Path::new("a");
    assert_eq!(w.files()[path].kind(), "Both modified");
    let d = w.open(path, c).unwrap();
    for i in 0..3 {
        assert_eq!(
            d.source(i).unwrap(),
            f.git(&["show", &format!(":{}:a", i + 1)])
        )
    }
    let r = &d.regions()[0];
    let text = std::str::from_utf8(d.working().unwrap())
        .unwrap()
        .replace("before", "manual");
    let draft = r.apply(&text, Choice::Both).unwrap();
    assert_eq!(draft, "manual\nours\ntheirs\nafter\n");
    assert!(r.apply(&draft, Choice::Current).is_err());
    let root = f.temp.path().join("recovery");
    assert!(
        d.publish(Resolution::Working, Action::Stage, &root, c)
            .is_err()
    );
    #[cfg(unix)]
    {
        d.publish(Resolution::Text(draft.clone()), Action::Save, &root, c)
            .unwrap();
        assert!(!f.git(&["ls-files", "-u"]).is_empty());
        assert_eq!(fs::read_to_string(f.root.join("a")).unwrap(), draft);
        assert!(
            d.publish(Resolution::Incoming, Action::SaveAndStage, &root, c)
                .is_err()
        );
        workspace(&f)
            .open(path, c)
            .unwrap()
            .publish(Resolution::Working, Action::Stage, &root, c)
            .unwrap();
        assert!(f.git(&["ls-files", "-u"]).is_empty());
        assert_eq!(f.git(&["show", ":a"]), draft.as_bytes());
        assert!(f.root.join(".git/MERGE_HEAD").exists());
    }
}
#[test]
fn preserves_edits() {
    let f = conflict();
    let c = &Cancel::default();
    let d = workspace(&f).open(Path::new("a"), c).unwrap();
    let root = f.temp.path().join("recovery");
    let bytes = f.git(&["ls-files", "-su"]);
    f.write("a", "external");
    assert_eq!(
        d.publish(Resolution::Current, Action::SaveAndStage, &root, c),
        Err(Failure::Stale)
    );
    assert_eq!(f.git(&["ls-files", "-su"]), bytes);
    let d = workspace(&f).open(Path::new("a"), c).unwrap();
    f.write(".git/index.lock", "busy");
    assert_eq!(
        d.publish(Resolution::Working, Action::Stage, &root, c),
        Err(Failure::IndexLock)
    );
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"external");
}
fn start(f: &Fixture) {
    f.git(&["merge", "--abort"]);
    let c = &Cancel::default();
    let cat = flux_git::branches::Catalog::inspect(
        Repository::open(&f.root, c)
            .unwrap()
            .snapshot(0, Default::default(), c)
            .unwrap()
            .into(),
        c,
    )
    .unwrap();
    let p = cat.preview("refs/heads/topic", c).unwrap();
    cat.start_merge(&p, c).unwrap()
}
#[test]
fn abort_checks_disk() {
    let f = conflict();
    start(&f);
    let w = workspace(&f);
    let c = &Cancel::default();
    let p = w.review(Finish::Abort, c).unwrap();
    let path = f.root.join("a");
    let old = fs::read(&path).unwrap();
    f.write("a", "manual");
    assert!(w.finish(&p, "", c).is_err());
    f.write("a", old);
    w.finish(&p, "", c).unwrap();
    assert!(f.git(&["status", "--porcelain"]).is_empty());
}
#[test]
fn merge_continue() {
    let f = conflict();
    start(&f);
    let c = &Cancel::default();
    assert!(workspace(&f).review(Finish::Continue, c).is_err());
    f.write("a", "manual\n");
    let d = workspace(&f).open(Path::new("a"), c).unwrap();
    d.publish(Resolution::Working, Action::Stage, f.temp.path(), c)
        .unwrap();
    let w = workspace(&f);
    let p = w.review(Finish::Continue, c).unwrap();
    w.finish(&p, "Merge topic", c).unwrap();
    assert_eq!(
        f.git(&["rev-parse", "HEAD^2"]),
        f.git(&["rev-parse", "topic"])
    );
}
#[test]
fn external_pick_revert() {
    for pick in [true, false] {
        let f = conflict();
        f.git(&["merge", "--abort"]);
        if pick {
            assert_eq!(f.run(&["cherry-pick", "topic"]).status.code(), Some(1))
        } else {
            f.write("a", "other");
            f.commit();
            assert_eq!(
                f.run(&["revert", "--no-edit", "HEAD^"]).status.code(),
                Some(1)
            )
        }
        let c = &Cancel::default();
        f.write("a", "merged");
        f.git(&["add", "a"]);
        let w = workspace(&f);
        let p = w.review(Finish::Continue, c).unwrap();
        w.finish(&p, "Resolved", c).unwrap();
        assert!(workspace(&f).operation().is_none());
    }
}

#[test]
fn intentional_stops() {
    for kind in [Manual::CherryPick, Manual::Revert, Manual::Stash] {
        let f = conflict();
        f.git(&["merge", "--abort"]);
        let target = match kind {
            Manual::CherryPick => "topic",
            Manual::Revert => {
                f.write("a", "before\nnew\nafter\n");
                f.commit();
                "HEAD^"
            }
            Manual::Stash => {
                f.git(&["checkout", "-qb", "save", "HEAD^"]);
                f.write("a", "before\nnew\nafter\n");
                f.git(&["stash", "push"]);
                f.git(&["checkout", "main"]);
                "refs/stash"
            }
        };
        let id = String::from_utf8(f.git(&["rev-parse", target])).unwrap();
        let c = &Cancel::default();
        let cat = flux_git::branches::Catalog::inspect(
            Repository::open(&f.root, c)
                .unwrap()
                .snapshot(0, Default::default(), c)
                .unwrap()
                .into(),
            c,
        )
        .unwrap();
        let p = cat.manual(kind, id.trim(), c).unwrap();
        cat.start_manual(&p, c).unwrap();
        let w = workspace(&f);
        assert_eq!(w.files().len(), 1);
        if kind == Manual::Stash {
            assert!(w.operation().is_none());
            assert_eq!(f.git(&["rev-parse", "refs/stash"]), id.as_bytes());
            assert!(w.review(Finish::Continue, c).is_err());
            assert_eq!(w.stash_source(), Some(id.trim()));
            f.write("a", "merged");
            let d = w.open(Path::new("a"), c).unwrap();
            d.publish(Resolution::Working, Action::Stage, f.temp.path(), c)
                .unwrap();
            assert_eq!(f.git(&["rev-parse", "refs/stash"]), id.as_bytes());
            let cat = flux_git::branches::Catalog::inspect(
                Repository::open(&f.root, c)
                    .unwrap()
                    .snapshot(0, Default::default(), c)
                    .unwrap()
                    .into(),
                c,
            )
            .unwrap();
            assert_eq!(cat.records(c).unwrap()[0].outcome, "complete")
        } else {
            let p = w.review(Finish::Abort, c).unwrap();
            w.finish(&p, "", c).unwrap();
            assert!(workspace(&f).operation().is_none())
        }
    }
}

#[test]
fn multi_file_stages_and_binary() {
    let f = Fixture::new();
    f.write("removed", "a");
    f.write("binary", [0, 1]);
    f.commit();
    f.git(&["checkout", "-qb", "other"]);
    f.write("added", "theirs\n");
    f.write("removed", "modified");
    f.write("binary", [0, 2]);
    f.commit();
    f.git(&["checkout", "main"]);
    f.write("added", "ours\n");
    f.git(&["rm", "removed"]);
    f.write("binary", [0, 3]);
    f.commit();
    assert!(!f.run(&["merge", "other"]).status.success());
    let c = &Cancel::default();
    let w = workspace(&f);
    assert_eq!(w.files().len(), 3);
    assert_eq!(w.files()[Path::new("removed")].kind(), "Deleted in stage 2");
    let d = w.open(Path::new("added"), c).unwrap();
    assert_eq!(d.source(0), None);
    let path = Path::new("binary");
    let binary = w.open(path, c).unwrap();
    assert!(!binary.editable());
    assert_eq!(binary.source(2).unwrap(), [0, 2]);
    let other = f.git(&["ls-files", "-su", "--", "removed", "added"]);
    let root = f.temp.path().join("recovery");
    binary
        .publish(Resolution::Current, Action::Stage, &root, c)
        .unwrap();
    assert_eq!(f.git(&["show", ":binary"]), [0, 3]);
    assert_eq!(other, f.git(&["ls-files", "-su", "--", "removed", "added"]));
    fs::remove_file(f.root.join("removed")).unwrap();
    workspace(&f)
        .open(Path::new("removed"), c)
        .unwrap()
        .publish(Resolution::Working, Action::Stage, &root, c)
        .unwrap();
    assert!(f.git(&["ls-files", "-s", "--", "removed"]).is_empty());
}
#[test]
fn cancellation_and_manual_blocks() {
    let f = conflict();
    let c = &Cancel::default();
    let w = workspace(&f);
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(w.open(Path::new("a"), &cancelled).is_err());
    f.write(
        "a",
        "before\n<<<<<<< HEAD\nmanual\n=======\ntheirs\n>>>>>>> topic\nafter\n",
    );
    let doc = w.open(Path::new("a"), c).unwrap();
    assert!(doc.regions().is_empty());
    let mut contents = String::from("before\n");
    contents.push_str(&"x".repeat(65536));
    f.write("a", contents);
    assert!(!w.open(Path::new("a"), c).unwrap().editable());
}
#[test]
fn private_drafts_detect_stale_bytes_and_revisions() {
    let f = conflict();
    let c = &Cancel::default();
    let path = Path::new("a");
    let dir = f.temp.path().join("drafts");
    let d = workspace(&f).open(path, c).unwrap();
    d.write_draft(&dir, 0, Some("first".into())).unwrap();
    assert!(d.write_draft(&dir, 0, Some("lost".into())).is_err());
    let (v, ok) = workspace(&f)
        .open(path, c)
        .unwrap()
        .read_draft(&dir)
        .unwrap()
        .unwrap();
    assert!(ok);
    assert_eq!(v.text, "first");
    f.write("a", "external\n");
    let newer = workspace(&f).open(path, c).unwrap();
    assert!(!newer.read_draft(&dir).unwrap().unwrap().1);
    assert!(
        newer
            .write_draft(&dir, v.revision(), Some("overwrite".into()))
            .is_err()
    );
    newer.write_draft(&dir, v.revision(), None).unwrap();
    assert!(d.read_draft(&dir).unwrap().is_none());
    assert_eq!(fs::read(f.root.join(path)).unwrap(), b"external\n");
}
