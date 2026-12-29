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
fn linear() -> Fixture {
    let f = repo();
    for name in ["second", "third"] {
        f.write(name, name);
        f.git(&["add", "."]);
        f.git(&["commit", "-qm", name]);
    }
    f
}
#[test]
fn rewrite_preserves_original() {
    let f = linear();
    let c = &Cancel::default();
    let a = catalog(&f);
    let old = id(&f, "HEAD");
    let before = fs::read(f.root.join(".git/index")).unwrap();
    let mut r = a.rebase(&id(&f, "HEAD~1"), c).unwrap();
    r.rows.swap(0, 1);
    r.rows[0].action = Instruction::Reword;
    r.rows[0].message = "Revised".into();
    let p = a.prepare(r.request(), c).unwrap();
    assert_eq!(before, fs::read(f.root.join(".git/index")).unwrap());
    assert_eq!(old, id(&f, "HEAD"));
    let v = a.execute(&p, c).unwrap();
    assert_eq!(id(&f, &v.protected), old);
    assert_eq!(id(&f, "HEAD"), v.tip);
    assert_eq!(id(&f, "HEAD^{tree}"), id(&f, &format!("{old}^{{tree}}")));
    assert_eq!(f.git(&["log", "-2", "--format=%s"]), b"second\nRevised\n");
    assert!(a.execute(&p, c).is_err());
}
#[test]
fn squash_fixup_drop_and_invalid() {
    let f = linear();
    let c = &Cancel::default();
    let a = catalog(&f);
    let mut r = a.rebase(&id(&f, "HEAD~1"), c).unwrap();
    assert!(a.rebase(&id(&f, "HEAD~2"), c).is_err());
    r.rows[0].action = Instruction::Squash;
    assert!(a.prepare(r.request(), c).is_err());
    r.rows[0].action = Instruction::Pick;
    r.rows[1].action = Instruction::Fixup;
    let p = a.prepare(r.request(), c).unwrap();
    assert_eq!(p.steps()[0].message, "second\n");
    r.rows[1].action = Instruction::Drop;
    let p = a.prepare(r.request(), c).unwrap();
    assert_eq!(p.result_tree(), id(&f, "HEAD~1^{tree}"));
    r.rows[1].action = Instruction::Squash;
    let p = a.prepare(r.request(), c).unwrap();
    assert_eq!(p.steps()[0].message, "second\n\nthird\n");
    a.execute(&p, c).unwrap();
    assert_eq!(id(&f, "HEAD^"), r.base());
}
#[test]
fn repeat_conflicts_and_restart() {
    let f = repo();
    f.git(&["checkout", "-qb", "topic"]);
    f.write("a", "other\n");
    f.commit();
    let onto = id(&f, "HEAD");
    f.git(&["checkout", "main"]);
    for value in ["two\n", "three\n"] {
        f.write("a", value);
        f.commit()
    }
    let a = catalog(&f);
    let c = &Cancel::default();
    let mut r = a.rebase(&id(&f, "HEAD~1"), c).unwrap();
    r.onto = onto;
    let saved = f.temp.path().join("private");
    for (i, v) in ["first resolution\n", "final resolution\n"]
        .iter()
        .enumerate()
    {
        let p = a.prepare(r.request(), c).unwrap();
        let pause = p.pause().unwrap();
        assert_eq!(pause.position, i);
        assert!(a.execute(&p, c).is_err());
        assert_eq!(fs::read(f.root.join("a")).unwrap(), b"three\n");
        let cp = a
            .checkpoint(r.clone(), i, i as u64, Some((pause, v.to_string())))
            .unwrap();
        a.store_checkpoint(&saved, cp.clone(), false).unwrap();
        assert!(a.store_checkpoint(&saved, cp, false).is_err());
        let cp = catalog(&f).resume(&saved).unwrap().unwrap();
        let s = cp.draft(pause).unwrap().to_owned();
        r = cp.plan;
        r.answer(pause, s).unwrap()
    }
    let p = a.prepare(r.request(), c).unwrap();
    a.execute(&p, c).unwrap();
    assert_eq!(id(&f, "HEAD~2"), r.onto);
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"final resolution\n");
}
#[test]
fn edit_skip_and_checkpoint_abort() {
    let f = linear();
    let c = &Cancel::default();
    let a = catalog(&f);
    let old = id(&f, "HEAD");
    let mut r = a.rebase(&id(&f, "HEAD~1"), c).unwrap();
    r.rows[0].action = Instruction::Edit;
    let p = a.prepare(r.request(), c).unwrap();
    let stop = p.pause().unwrap();
    assert!(stop.path.is_none());
    let dir = f.temp.path().join("session");
    a.store_checkpoint(
        &dir,
        a.checkpoint(r.clone(), 0, 0, Some((stop, "changed".into())))
            .unwrap(),
        false,
    )
    .unwrap();
    let saved = catalog(&f).resume(&dir).unwrap().unwrap();
    assert_eq!(saved.draft(stop), Some("changed"));
    a.store_checkpoint(&dir, saved, true).unwrap();
    assert!(a.resume(&dir).unwrap().is_none());
    assert_eq!(id(&f, "HEAD"), old);
    r.answer(stop, "amended".into()).unwrap();
    let p = a.prepare(r.request(), c).unwrap();
    assert_eq!(p.steps()[0].message, "amended");
    r.rows[0].action = Instruction::Drop;
    let p = a.prepare(r.request(), c).unwrap();
    assert!(p.mapping()[0].1.is_none());
    let result = a.execute(&p, c).unwrap();
    assert_eq!(p.mapping()[1].1.as_ref(), Some(&result.tip));
    assert!(!f.root.join("second").exists());
    assert!(f.root.join("third").exists());
}
#[test]
fn autosquash_stale_dirty_and_external_sequence() {
    let f = linear();
    let c = &Cancel::default();
    f.write("extra", "test");
    f.git(&["add", "."]);
    f.git(&["commit", "-qm", "fixup! second"]);
    let a = catalog(&f);
    let mut r = a.rebase(&id(&f, "HEAD~2"), c).unwrap();
    assert_eq!(r.autosquash(), 1);
    assert_eq!(r.rows[1].action, Instruction::Fixup);
    let p = a.prepare(r.request(), c).unwrap();
    assert_eq!(p.mapping()[0].1, p.mapping()[1].1);
    f.write("extra", "new");
    assert!(a.execute(&p, c).is_err());
    assert_eq!(fs::read(f.root.join("extra")).unwrap(), b"new");
    f.write("extra", "test");
    let seq = f.root.join(".git/rebase-merge");
    fs::create_dir(&seq).unwrap();
    fs::write(seq.join("git-rebase-todo"), "exec false\n").unwrap();
    assert!(a.execute(&p, c).is_err());
    assert_eq!(
        fs::read(seq.join("git-rebase-todo")).unwrap(),
        b"exec false\n"
    );
}
#[test]
fn cancelled_duplicate_and_corrupt_session() {
    let f = linear();
    let c = &Cancel::default();
    let a = catalog(&f);
    let mut r = a.rebase(&id(&f, "HEAD~1"), c).unwrap();
    let dir = f.temp.path().join("session");
    let cp = a.checkpoint(r.clone(), 0, 0, None).unwrap();
    a.store_checkpoint(&dir, cp.clone(), false).unwrap();
    let file = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    fs::write(&file, b"broken").unwrap();
    assert!(a.resume(&dir).is_err());
    assert!(a.store_checkpoint(&dir, cp, true).is_err());
    assert_eq!(fs::read(file).unwrap(), b"broken");
    r.rows[1] = r.rows[0].clone();
    assert!(a.prepare(r.request(), c).is_err());
    c.cancel();
    assert!(a.rebase(&id(&f, "HEAD"), c).is_err());
}

#[test]
fn pre_rebase_hook_appearing_after_review_blocks_publication() {
    let f = linear();
    let c = &Cancel::default();
    let a = catalog(&f);
    let old = id(&f, "HEAD");
    let mut plan = a.rebase(&old, c).unwrap();
    plan.rows[0].action = Instruction::Reword;
    plan.rows[0].message = "reviewed".into();
    let preview = a.prepare(plan.request(), c).unwrap();
    let hooks = f.root.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    fs::write(hooks.join("pre-rebase"), "exit 1").unwrap();
    assert!(matches!(
        a.execute(&preview, c),
        Err(flux_git::branches::Issue::Local(
            flux_git::mutation::Failure::Hooks
        ))
    ));
    assert_eq!(id(&f, "HEAD"), old);
    assert!(a.records(c).unwrap().is_empty());
}
#[test]
fn linked_worktrees_separate_sessions_and_checkout() {
    let f = linear();
    let path = f.temp.path().join("linked");
    f.git(&[
        "worktree",
        "add",
        "-qb",
        "other",
        path.to_str().unwrap(),
        "HEAD",
    ]);
    let c = &Cancel::default();
    let main = catalog(&f);
    let old = id(&f, "HEAD");
    let a = Catalog::inspect(
        Repository::open(&path, c)
            .unwrap()
            .snapshot(0, Default::default(), c)
            .unwrap()
            .into(),
        c,
    )
    .unwrap();
    let mut plan = a.rebase(&old, c).unwrap();
    plan.rows[0].action = Instruction::Reword;
    plan.rows[0].message = "linked".into();
    let dir = f.temp.path().join("sessions");
    a.store_checkpoint(&dir, a.checkpoint(plan.clone(), 0, 0, None).unwrap(), false)
        .unwrap();
    assert!(main.resume(&dir).unwrap().is_none());
    let preview = a.prepare(plan.request(), c).unwrap();
    let new = a.execute(&preview, c).unwrap();
    assert_eq!(id(&f, "main"), old);
    assert_eq!(id(&f, "other"), new.tip);
    assert_eq!(fs::read(f.root.join("third")).unwrap(), b"third");
    assert!(main.records(c).unwrap().is_empty());
}
#[test]
fn transplant_matches_git_rebase_tree_and_authorship() {
    let f = linear();
    let original = id(&f, "HEAD");
    f.git(&["checkout", "-qb", "base", "HEAD~2"]);
    f.write("upstream", "change");
    f.commit();
    let onto = id(&f, "HEAD");
    f.git(&["checkout", "-qb", "reference", &original]);
    f.git(&["rebase", "base"]);
    let expected = f.git(&["log", "-2", "--format=%T %an %ae %at %s"]);
    f.git(&["checkout", "main"]);
    let c = &Cancel::default();
    let a = catalog(&f);
    let mut r = a.rebase(&id(&f, "HEAD~1"), c).unwrap();
    r.onto = onto;
    let p = a.prepare(r.request(), c).unwrap();
    a.execute(&p, c).unwrap();
    assert_eq!(
        expected,
        f.git(&["log", "-2", "--format=%T %an %ae %at %s"])
    );
    assert_eq!(id(&f, "HEAD~2"), r.onto);
}
