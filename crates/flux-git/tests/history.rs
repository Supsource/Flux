mod support;
use flux_git::{Cancel, Repository, branches::Catalog, history::*};
use std::sync::Arc;
use support::Fixture;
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
#[test]
fn topology_pages_search_and_merge_diffs() {
    let f = Fixture::new();
    let c = &Cancel::default();
    assert!(
        catalog(&f)
            .walk(&Query::default(), c)
            .unwrap()
            .cursor
            .page(1)
            .unwrap()
            .is_empty()
    );
    f.write("root", "initial");
    f.commit();
    f.git(&["checkout", "-qb", "side"]);
    f.write("sub/é", "topic");
    f.commit();
    f.git(&["checkout", "main"]);
    f.write("main", "main");
    f.commit();
    f.git(&["merge", "--no-ff", "side", "-m", "Join topic"]);
    let a = catalog(&f);
    let mut w = a.walk(&Query::default(), c).unwrap();
    let mut rows = vec![];
    while w.cursor.more() {
        rows.extend(w.cursor.page(1).unwrap())
    }
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        String::from_utf8(f.git(&["rev-list", "--topo-order", "HEAD"]))
            .unwrap()
            .lines()
            .collect::<Vec<_>>()
    );
    let mut full = a.walk(&Query::default(), c).unwrap();
    let batch = full.cursor.page(64).unwrap();
    for (x, y) in rows.iter().zip(batch) {
        assert_eq!(x.graph, y.graph)
    }
    let id = &rows[0].id;
    assert_eq!(a.jump(&rows[0].short, c).unwrap(), *id);
    assert_eq!(
        a.changes(id, 0, c).unwrap().files[0].path.to_str(),
        Some("sub/é")
    );
    assert_eq!(
        a.changes(id, 1, c).unwrap().files[0].path.to_str(),
        Some("main")
    );
    let root = &rows.last().unwrap().id;
    let d = a.detail(root, c).unwrap();
    let files = a.directory(&d.tree, c).unwrap();
    assert_eq!(files[0].name.to_str(), Some("root"));
    f.write("root", "dirty");
    a.changes(root, 0, c).unwrap().file(0, false, c).unwrap();
    a.preview_file(root, std::path::Path::new(""), &files[0])
        .unwrap()
        .file(0, false, c)
        .unwrap();
    for (q, n) in [
        (
            Query {
                message: "JOIN".into(),
                ..Default::default()
            },
            1,
        ),
        (
            Query {
                path: "main".into(),
                ..Default::default()
            },
            1,
        ),
        (
            Query {
                first_parent: true,
                ..Default::default()
            },
            3,
        ),
        (
            Query {
                author: "fixture".into(),
                ..Default::default()
            },
            4,
        ),
    ] {
        let mut w = a.walk(&q, c).unwrap();
        let matches = w.cursor.page(9).unwrap();
        assert_eq!(matches.len(), n, "{q:?}");
        assert_eq!(matches[0].graph.is_none(), q.filtered());
    }
    c.cancel();
    assert!(a.walk(&Query::default(), c).is_err());
}
#[test]
fn local_tags_guard_raw_identity_and_index() {
    let f = Fixture::new();
    f.git(&["config", "user.name", "Fixture"]);
    f.git(&["config", "user.email", "fixture@example.invalid"]);
    f.write("file", "base");
    f.commit();
    f.write("file", "dirty");
    let c = &Cancel::default();
    let index = std::fs::read(f.root.join(".git/index")).unwrap();
    let id = catalog(&f).head().unwrap().tip.clone();
    let create = |msg: &str| TagEdit::Create {
        commit: id.clone(),
        message: msg.into(),
    };
    assert!(catalog(&f).tag("../bad", create(""), c).is_err());
    for msg in ["", "Release"] {
        catalog(&f).tag("v1", create(msg), c).unwrap();
        let a = catalog(&f);
        assert!(a.tag("v1", create(""), c).is_err());
        let d = a.detail(&id, c).unwrap();
        let tag = &d.tags[0];
        assert_eq!(tag.annotation.is_none(), msg.is_empty());
        assert!(
            a.tag(
                "v1",
                TagEdit::Delete {
                    expected: "0".repeat(40)
                },
                c
            )
            .is_err()
        );
        a.tag(
            "v1",
            TagEdit::Delete {
                expected: tag.raw.clone(),
            },
            c,
        )
        .unwrap();
    }
    assert_eq!(std::fs::read(f.root.join(".git/index")).unwrap(), index);
    assert_eq!(std::fs::read(f.root.join("file")).unwrap(), b"dirty");
    assert_eq!(catalog(&f).head().unwrap().tip, id);
}

#[test]
fn disconnected_scopes_detached_and_pinned_walk() {
    let f = Fixture::new();
    let c = &Cancel::default();
    f.write("a", "a");
    f.commit();
    f.git(&["tag", "old"]);
    f.git(&["checkout", "--orphan", "other"]);
    f.git(&["rm", "-qf", "a"]);
    f.write("b", "b");
    f.commit();
    f.git(&["checkout", "--detach", "HEAD"]);
    f.git(&["branch", "-D", "other"]);
    let a = catalog(&f);
    for (scope, n) in [
        (Scope::Head, 1),
        (Scope::Local, 1),
        (Scope::All, 2),
        (Scope::Tip("refs/tags/old".into()), 1),
    ] {
        let mut w = a
            .walk(
                &Query {
                    scope,
                    ..Default::default()
                },
                c,
            )
            .unwrap();
        let rows = w.cursor.page(128).unwrap();
        assert_eq!(rows.len(), n);
        assert!(
            rows.iter()
                .all(|r| r.parents.is_empty() && !r.graph.as_ref().unwrap().incoming)
        );
    }
    let mut w = a
        .walk(
            &Query {
                scope: Scope::All,
                ..Default::default()
            },
            c,
        )
        .unwrap();
    let first = w.cursor.page(1).unwrap();
    f.write("c", "c");
    f.commit();
    let next = w.cursor.page(4).unwrap();
    assert_eq!(next.len(), 1);
    assert_ne!(first[0].id, next[0].id);
    assert!(a.jump("HEAD~1", c).is_err());
    assert!(
        a.walk(
            &Query {
                path: "../escape".into(),
                ..Default::default()
            },
            c
        )
        .is_err()
    );
}
#[test]
fn tag_stale_signing_and_cancellation() {
    let f = Fixture::new();
    f.write("a", "a");
    f.commit();
    let c = &Cancel::default();
    let a = catalog(&f);
    let id = a.head().unwrap().tip.clone();
    let create = || TagEdit::Create {
        commit: id.clone(),
        message: String::new(),
    };
    f.git(&["tag", "moved"]);
    assert!(a.tag("new", create(), c).is_err());
    let a = catalog(&f);
    f.write("a", "b");
    f.commit();
    f.git(&["tag", "-f", "moved"]);
    assert!(
        a.tag(
            "moved",
            TagEdit::Delete {
                expected: id.clone()
            },
            c
        )
        .is_err()
    );
    assert_eq!(
        f.git(&["rev-parse", "moved"]),
        f.git(&["rev-parse", "HEAD"])
    );
    f.git(&["config", "tag.gpgSign", "true"]);
    let a = catalog(&f);
    assert!(a.tag("new", create(), c).is_err());
    let mut w = a.walk(&Query::default(), c).unwrap();
    w.cursor.page(1).unwrap();
    c.cancel();
    assert!(w.cursor.page(9).is_err());
    assert!(!w.cursor.more());
}
#[test]
fn binary_and_literal_paths() {
    let f = Fixture::new();
    let c = &Cancel::default();
    f.write("-a[1]", "ordinary");
    f.write("binary", [0, 1, 2, 3]);
    f.commit();
    f.write("-a1", "other");
    f.commit();
    let a = catalog(&f);
    let mut w = a
        .walk(
            &Query {
                path: "-a[1]".into(),
                ..Default::default()
            },
            c,
        )
        .unwrap();
    let rows = w.cursor.page(8).unwrap();
    assert_eq!(rows.len(), 1);
    let id = &rows[0].id;
    let tree = a.directory(&a.detail(id, c).unwrap().tree, c).unwrap();
    let item = tree
        .iter()
        .find(|e| e.name.to_str() == Some("binary"))
        .unwrap();
    let preview = a
        .preview_file(id, std::path::Path::new(""), item)
        .unwrap()
        .file(0, false, c)
        .unwrap();
    assert!(matches!(preview.body, flux_git::diff::Body::Binary));
}

#[test]
fn bare_and_shallow_boundaries() {
    let f = Fixture::new();
    f.write("a", "v1");
    f.commit();
    f.write("a", "v2");
    f.commit();
    let c = &Cancel::default();
    for bare in [false, true] {
        let dest = f.temp.path().join(if bare { "mirror" } else { "shallow" });
        let option = if bare { "--bare" } else { "--depth=1" };
        f.git(&["clone", "--no-local", option, ".", dest.to_str().unwrap()]);
        let snapshot = Repository::open(&dest, c)
            .unwrap()
            .snapshot(0, Default::default(), c)
            .unwrap();
        let a = Arc::new(Catalog::inspect(snapshot.into(), c).unwrap());
        let mut w = a.walk(&Query::default(), c).unwrap();
        let rows = w.cursor.page(128).unwrap();
        assert_eq!(rows.len(), if bare { 2 } else { 1 });
        assert_eq!(a.detail(&rows[0].id, c).unwrap().parents.len(), 1);
        if bare {
            a.changes(&rows[0].id, 0, c)
                .unwrap()
                .file(0, false, c)
                .unwrap();
        } else {
            assert!(rows[0].parents.is_empty());
            assert!(a.changes(&rows[0].id, 0, c).is_err());
        }
    }
}
