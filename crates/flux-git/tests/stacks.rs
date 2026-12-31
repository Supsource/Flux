mod support;
use flux_git::{Cancel, Repository, advanced::stacks::*, branches::Issue};
use support::Fixture;
fn init() -> Fixture {
    let f = Fixture::new();
    f.git(&["config", "user.name", "Fixture"]);
    f.git(&["config", "user.email", "test@example.invalid"]);
    f.write("base", "one");
    f.commit();
    for branch in ["a", "b", "c"] {
        f.git(&["switch", "-qc", branch]);
        f.write(branch, branch);
        f.commit();
    }
    f.git(&["switch", "-q", "main"]);
    f.write("new", "new");
    f.commit();
    f
}
fn open(f: &Fixture) -> Workspace {
    let c = Cancel::default();
    let snap = Repository::open(&f.root, &c)
        .unwrap()
        .snapshot(0, Default::default(), &c)
        .unwrap();
    Workspace::open(snap.into(), &f.root.with_file_name("stacks"), &c).unwrap()
}
fn edit(f: &Fixture, e: Edit) {
    let w = open(f);
    let c = Cancel::default();
    let p = w.propose(1, e, &c).unwrap();
    w.accept(&p, &c).unwrap()
}
fn adopt(f: &Fixture) {
    edit(
        f,
        Edit::Create {
            name: "Series".into(),
            base: "refs/heads/main".into(),
        },
    );
    for (index, branch) in ["a", "b", "c"].iter().enumerate() {
        edit(
            f,
            Edit::Adopt {
                branch: format!("refs/heads/{branch}"),
                index,
            },
        );
    }
}
fn rev(f: &Fixture, n: &str) -> String {
    String::from_utf8(f.git(&["rev-parse", n]))
        .unwrap()
        .trim()
        .into()
}
#[test]
fn publish_and_recover() {
    let f = init();
    adopt(&f);
    let w = open(&f);
    let c = Cancel::default();
    let original = rev(&f, "b");
    let before = f.git(&["show-ref"]);
    let objects = f.git(&["count-objects", "-v"]);
    let index = std::fs::read(f.root.join(".git/index")).unwrap();
    let p = w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).unwrap();
    assert_eq!(p.mapping().len(), 3);
    assert_eq!(f.git(&["show-ref"]), before);
    assert_eq!(objects, f.git(&["count-objects", "-v"]));
    assert!(w.compare(1, 2, false, &c).unwrap().files.len() == 1);
    w.publish(&p, &c).unwrap();
    assert_eq!(index, std::fs::read(f.root.join(".git/index")).unwrap());
    assert_eq!(rev(&f, "c~3"), rev(&f, "main"));
    assert_eq!(rev(&f, "b~1"), rev(&f, "a"));
    assert_eq!(f.git(&["show", "c:new"]), b"new");
    let w = open(&f);
    assert!(
        w.health(1, &c)
            .unwrap()
            .iter()
            .all(|r| r.state == "Aligned")
    );
    w.recover(w.history()[0].id, 1, "saved".into(), &c).unwrap();
    assert_eq!(rev(&f, "saved"), original);
}
#[test]
fn stale_and_occupied() {
    let f = init();
    adopt(&f);
    let c = Cancel::default();
    let w = open(&f);
    let p = w
        .preview(&w.draft(1, Order::Earlier(2)).unwrap(), &c)
        .unwrap();
    f.git(&["worktree", "add", "-q", "../other", "b"]);
    let before = f.git(&["show-ref"]);
    assert_eq!(w.publish(&p, &c), Err(Issue::Occupied));
    assert_eq!(before, f.git(&["show-ref"]));
    edit(&f, Edit::Remove(2));
    assert!(w.publish(&p, &c).is_err());
    assert_eq!(before, f.git(&["show-ref"]));
}
#[test]
fn external_parent_rewrite() {
    let f = init();
    adopt(&f);
    f.git(&["switch", "a"]);
    f.write("replacement", "text");
    f.git(&["add", "replacement"]);
    f.git(&["commit", "--amend", "-qm", "amended"]);
    let w = open(&f);
    let c = Cancel::default();
    let plan = w.preview(&w.draft(1, Order::From(1)).unwrap(), &c).unwrap();
    assert_eq!(plan.mapping().len(), 2);
    w.publish(&plan, &c).unwrap();
    assert_eq!(rev(&f, "c~2"), rev(&f, "a"));
}
#[test]
fn checkpoint_reorder() {
    let f = init();
    adopt(&f);
    let c = Cancel::default();
    let w = open(&f);
    let p = w
        .preview(&w.draft(1, Order::Later(0)).unwrap(), &c)
        .unwrap();
    w.save_checkpoint(&p, None).unwrap();
    let w = open(&f);
    let p = w.preview(w.checkpoint().unwrap(), &c).unwrap();
    w.publish(&p, &c).unwrap();
    assert_eq!(rev(&f, "a~1"), rev(&f, "b"));
    assert!(!f.run(&["show", "b:a"]).status.success());
    assert_eq!(f.git(&["show", "a:b"]), b"b");
}

#[test]
fn conflict_draft_and_manual_result() {
    let f = init();
    f.git(&["switch", "a"]);
    f.write("base", "incoming\n");
    f.commit();
    f.git(&["switch", "main"]);
    f.write("base", "ours\n");
    f.commit();
    edit(
        &f,
        Edit::Create {
            name: "Fix".into(),
            base: "refs/heads/main".into(),
        },
    );
    edit(
        &f,
        Edit::Adopt {
            branch: "refs/heads/a".into(),
            index: 0,
        },
    );
    let c = Cancel::default();
    let w = open(&f);
    let p = w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).unwrap();
    assert!(p.pause().is_some());
    assert!(w.publish(&p, &c).is_err());
    w.save_checkpoint(&p, Some("draft".into())).unwrap();
    let w = open(&f);
    let p = w.preview(w.checkpoint().unwrap(), &c).unwrap();
    assert_eq!(p.text(), Some("draft"));
    let resolved = w
        .preview(&p.answer("merged\n".into()).unwrap(), &c)
        .unwrap();
    w.publish(&resolved, &c).unwrap();
    assert_eq!(f.git(&["show", "a:base"]), b"merged\n");
    assert_eq!(std::fs::read(f.root.join("base")).unwrap(), b"ours\n");
}
#[test]
fn competing_writer_preserved_and_original_refs_reconciled() {
    let f = init();
    adopt(&f);
    let w = open(&f);
    let c = Cancel::default();
    let p = w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).unwrap();
    let lock = f.root.join(".git/refs/heads/b.lock");
    std::fs::write(&lock, b"other").unwrap();
    let refs = f.git(&["show-ref", "--heads"]);
    assert_eq!(w.publish(&p, &c), Err(Issue::Uncertain));
    assert_eq!(refs, f.git(&["show-ref", "--heads"]));
    assert_eq!(std::fs::read(lock).unwrap(), b"other");
    let w = open(&f);
    assert!(w.pending().is_some());
    assert!(w.publish(&p, &c).is_err());
    assert!(!w.reconcile(&c).unwrap());
    assert!(open(&f).pending().is_none())
}
fn file(f: &Fixture) -> std::path::PathBuf {
    std::fs::read_dir(f.root.with_file_name("stacks"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
}
#[test]
fn interrupted_after_git_before_metadata() {
    let f = init();
    adopt(&f);
    let w = open(&f);
    let c = Cancel::default();
    let p = w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).unwrap();
    w.publish(&p, &c).unwrap();
    let path = file(&f);
    let mut b: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut r = b["history"].as_array_mut().unwrap().pop().unwrap();
    r["published"] = false.into();
    b["stacks"] = r["before"].clone();
    b["pending"] = r;
    std::fs::write(&path, serde_json::to_vec(&b).unwrap()).unwrap();
    let x = &p.record().changes[1];
    f.git(&["update-ref", &x.reference, &x.old, &x.new]);
    assert_eq!(open(&f).reconcile(&c), Err(Issue::Uncertain));
    assert!(open(&f).pending().is_some());
    f.git(&["update-ref", &x.reference, &x.new, &x.old]);
    assert!(open(&f).reconcile(&c).unwrap());
    assert!(open(&f).history()[0].published);
}
#[test]
fn distinct_stacks_constraints_and_invalid_storage() {
    let f = init();
    adopt(&f);
    let c = Cancel::default();
    let w = open(&f);
    for name in ["a", "main"] {
        assert!(
            w.propose(
                1,
                Edit::Adopt {
                    branch: format!("refs/heads/{name}"),
                    index: 1
                },
                &c
            )
            .is_err()
        )
    }
    let e = Edit::Create {
        name: "Next".into(),
        base: "refs/heads/main".into(),
    };
    let p = w.propose(0, e, &c).unwrap();
    w.accept(&p, &c).unwrap();
    assert!(w.accept(&p, &c).is_err());
    assert_eq!(open(&f).stacks().len(), 2);
    let path = file(&f);
    std::fs::write(&path, b"{bad").unwrap();
    assert!(w.accept(&p, &c).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"{bad")
}

#[test]
fn boundary_move_keeps_commit_graph_and_exact_trees() {
    let f = init();
    f.git(&["switch", "c"]);
    f.write("extra", "last");
    f.commit();
    f.git(&["switch", "main"]);
    f.git(&["reset", "--hard", "main~1"]);
    adopt(&f);
    let w = open(&f);
    let c = Cancel::default();
    let head = rev(&f, "c");
    let old = rev(&f, "b");
    let p = w
        .preview(&w.draft(1, Order::Promote(2)).unwrap(), &c)
        .unwrap();
    assert_eq!(p.record().changes.len(), 1);
    assert!(p.mapping().is_empty());
    w.publish(&p, &c).unwrap();
    assert_eq!(rev(&f, "c"), head);
    assert_eq!(rev(&f, "b"), rev(&f, "c~1"));
    assert_eq!(rev(&f, "b~1"), old);
    assert_eq!(open(&f).stacks()[0].nodes[2].boundary, rev(&f, "b"))
}
#[test]
fn split_move_insert_and_remove_preserve_git() {
    let f = init();
    adopt(&f);
    let before = f.git(&["show-ref"]);
    let original = open(&f).stacks()[0].nodes[2].clone();
    edit(
        &f,
        Edit::Split {
            index: 2,
            name: "Suffix".into(),
        },
    );
    let w = open(&f);
    let c = Cancel::default();
    let p = w.propose(w.stacks()[1].id, Edit::MoveLeaf(1), &c).unwrap();
    w.accept(&p, &c).unwrap();
    assert!(open(&f).stacks()[0].nodes[2] == original);
    edit(&f, Edit::Remove(1));
    edit(
        &f,
        Edit::Adopt {
            branch: "refs/heads/b".into(),
            index: 1,
        },
    );
    assert_eq!(before, f.git(&["show-ref"]));
    assert_eq!(open(&f).compare(1, 2, true, &c).unwrap().files.len(), 4)
}

#[test]
fn changed_base_checkpoint_cancel_and_linked_family() {
    let f = init();
    adopt(&f);
    let w = open(&f);
    let c = Cancel::default();
    f.git(&["branch", "alternate", "main~1"]);
    let w2 = open(&f);
    let order = Order::Base("refs/heads/alternate".into());
    assert!(w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).is_err());
    let p = w2.preview(&w2.draft(1, order).unwrap(), &c).unwrap();
    assert_eq!(p.record().after[0].base, "refs/heads/alternate");
    let draft = w2.draft(1, Order::From(0)).unwrap();
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(w2.preview(&draft, &cancelled).is_err());
    let p = w2.preview(&draft, &c).unwrap();
    w2.save_checkpoint(&p, None).unwrap();
    f.git(&["worktree", "add", "-q", "../side", "b"]);
    let side = f.root.with_file_name("side");
    std::fs::write(side.join("b"), "dirty").unwrap();
    let snap = Repository::open(&side, &c)
        .unwrap()
        .snapshot(0, Default::default(), &c)
        .unwrap();
    let linked = Workspace::open(snap.into(), &f.root.with_file_name("stacks"), &c).unwrap();
    assert!(linked.stacks() == w2.stacks());
    assert!(linked.preview(linked.checkpoint().unwrap(), &c).is_err());
    let w = open(&f);
    let p = w.preview(w.checkpoint().unwrap(), &c).unwrap();
    assert_eq!(w.publish(&p, &c), Err(Issue::Occupied));
    assert_eq!(std::fs::read(side.join("b")).unwrap(), b"dirty");
    f.write("new", "again");
    f.commit();
    let w = open(&f);
    assert!(w.preview(w.checkpoint().unwrap(), &c).is_err());
    w.abandon().unwrap();
    assert!(open(&f).checkpoint().is_none());
}

#[test]
fn metadata_only_base_change_and_duplicate_source_rejection() {
    let f = init();
    f.git(&["branch", "old", "main~1"]);
    adopt(&f);
    let c = Cancel::default();
    let w = open(&f);
    let draft = w.draft(1, Order::Base("refs/heads/old".into())).unwrap();
    let before = f.git(&["show-ref"]);
    w.publish(&w.preview(&draft, &c).unwrap(), &c).unwrap();
    assert_eq!(before, f.git(&["show-ref"]));
    assert_eq!(open(&f).stacks()[0].base, "refs/heads/old");
    f.git(&["branch", "-f", "old", "a"]);
    let w = open(&f);
    assert!(w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).is_err());
}

#[test]
fn archive_keeps_original_objects_and_blocks_active_work() {
    let f = init();
    adopt(&f);
    let c = Cancel::default();
    let w = open(&f);
    let p = w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).unwrap();
    w.publish(&p, &c).unwrap();
    let id = p.record().id;
    let w = open(&f);
    let later = w
        .preview(&w.draft(1, Order::Later(0)).unwrap(), &c)
        .unwrap();
    w.save_checkpoint(&later, None).unwrap();
    assert!(open(&f).archive(id, &c).is_err());
    open(&f).abandon().unwrap();
    open(&f).archive(id, &c).unwrap();
    assert!(open(&f).history().is_empty());
    for x in &p.record().changes {
        assert_eq!(rev(&f, &x.backup), x.old)
    }
}

#[test]
fn ordered_relationships_match_git_and_preserve_missing_rows() {
    let f = init();
    adopt(&f);
    let c = Cancel::default();
    let before = f.git(&["show-ref"]);
    let w = open(&f);
    let edges = w.relationships(1, &c).unwrap();
    assert_eq!(edges.len(), 3);
    for (edge, (left, right)) in edges.iter().zip([("main", "a"), ("a", "b"), ("b", "c")]) {
        let edge = edge.as_ref().unwrap();
        assert_eq!(edge.left, rev(&f, left));
        assert_eq!(edge.right, rev(&f, right));
        let bases = String::from_utf8(f.git(&["merge-base", "--all", left, right])).unwrap();
        assert_eq!(edge.bases, bases.lines().collect::<Vec<_>>());
        assert_eq!(
            f.git(&[
                "rev-list",
                "--left-right",
                "--count",
                &format!("{left}...{right}")
            ]),
            format!("{}\t{}\n", edge.only_left, edge.only_right).as_bytes()
        );
    }
    assert_eq!(before, f.git(&["show-ref"]));
    c.cancel();
    assert!(w.relationships(1, &c).is_err());
    f.git(&["branch", "-D", "a"]);
    let edges = open(&f).relationships(1, &Cancel::default()).unwrap();
    assert!(matches!(edges.as_slice(), [None, None, Some(_)]));
}
