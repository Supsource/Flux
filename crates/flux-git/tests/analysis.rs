mod support;
use flux_git::{
    Cancel, Repository,
    branches::Catalog,
    history::{bisect::*, *},
};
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
fn series() -> Fixture {
    let f = repo();
    for i in 1..6 {
        f.write("a", format!("one\n{i}\n"));
        f.commit()
    }
    f
}
#[test]
fn blame_contents_and_options() {
    let f = series();
    let c = &Cancel::default();
    let a = catalog(&f);
    let head = id(&f, "HEAD");
    let b = a.blame(&head, "a", false, Default::default(), c).unwrap();
    assert_eq!(b.lines[0].commit.as_ref().unwrap(), &id(&f, "HEAD~5"));
    assert_eq!(b.lines[1].commit.as_ref().unwrap(), &head);
    f.write("a", "one\n  5\nworking\n");
    let v = a.blame(&head, "a", true, Default::default(), c).unwrap();
    assert!(v.lines[1].commit.is_none() && v.lines[2].commit.is_none());
    let v = a
        .blame(
            &head,
            "a",
            true,
            Options {
                whitespace: true,
                moves: true,
                copies: true,
            },
            c,
        )
        .unwrap();
    assert_eq!(v.lines[1].commit.as_ref(), Some(&head));
    assert!(
        a.blame(&head, "../a", false, Default::default(), c)
            .is_err()
    );
    f.write("a", b"a\0b");
    assert!(a.blame(&head, "a", true, Default::default(), c).is_err());
}
#[test]
fn rename_queries_and_range() {
    let f = repo();
    f.git(&["mv", "a", "new file"]);
    f.commit();
    f.write("new file", "one!\n");
    f.commit();
    let a = catalog(&f);
    let c = &Cancel::default();
    let rows = a.lineage(&id(&f, "HEAD"), "new file", c).unwrap().rows;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].previous.as_deref(), Some("a"));
    let find = |content| {
        a.walk(
            &Query {
                path: "new file".into(),
                content: Some(content),
                ..Default::default()
            },
            c,
        )
        .unwrap()
        .cursor
        .page(10)
        .unwrap()
    };
    assert_eq!(find(Content::Occurrences("one".into())).len(), 1);
    assert_eq!(find(Content::ChangedLines("one".into())).len(), 2);
    assert!(find(Content::ChangedLines(".*".into())).is_empty());
    assert_eq!(find(Content::Lines(1, 1))[0].id, id(&f, "HEAD"));
}
#[test]
fn checkout_restore_and_restart() {
    let f = series();
    let dir = f.temp.path().join("profile");
    let a = catalog(&f);
    let c = &Cancel::default();
    let original = id(&f, "HEAD");
    let plan = a.bisect_plan(&id(&f, "HEAD~5"), &original, c).unwrap();
    a.bisect_decide(&dir, &plan, Decision::Start, c).unwrap();
    let s = a.bisect_resume(&dir, c).unwrap().unwrap();
    a.bisect_decide(&dir, &s, Decision::Checkout, c).unwrap();
    assert_eq!(id(&f, "HEAD"), s.focus());
    assert_eq!(id(&f, "main"), original);
    let b = catalog(&f);
    let active = b.bisect_resume(&dir, c).unwrap().unwrap();
    assert_eq!(active.detached(), Some(s.focus()));
    let before = fs::read(f.root.join("a")).unwrap();
    f.write("a", "manual\n");
    assert!(b.bisect_decide(&dir, &active, Decision::End, c).is_err());
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"manual\n");
    f.write("a", before);
    let b = catalog(&f);
    b.bisect_decide(&dir, &active, Decision::Mark(Verdict::Bad), c)
        .unwrap();
    assert!(
        b.bisect_decide(&dir, &active, Decision::Mark(Verdict::Good), c)
            .is_err()
    );
    let next = b.bisect_resume(&dir, c).unwrap().unwrap();
    b.bisect_decide(&dir, &next, Decision::End, c).unwrap();
    assert_eq!(id(&f, "HEAD"), original);
    assert_eq!(f.git(&["branch", "--show-current"]), b"main\n");
    assert!(catalog(&f).bisect_resume(&dir, c).unwrap().is_none());
}
#[test]
fn ancestry_skipped_and_unique() {
    let f = series();
    let a = catalog(&f);
    let c = &Cancel::default();
    let dir = f.temp.path().join("bisect");
    for verdict in [Verdict::Skip, Verdict::Good] {
        let good = id(&f, "HEAD~5");
        let bad = id(&f, "HEAD");
        let plan = a.bisect_plan(&good, &bad, c).unwrap();
        assert!(a.bisect_plan(&bad, &good, c).is_err());
        a.bisect_decide(&dir, &plan, Decision::Start, c).unwrap();
        for _ in 0..6 {
            let s = a.bisect_resume(&dir, c).unwrap().unwrap();
            if s.candidate.is_none() {
                assert_eq!(
                    s.remaining.len(),
                    if verdict == Verdict::Skip { 5 } else { 1 }
                );
                a.bisect_decide(&dir, &s, Decision::End, c).unwrap();
                break;
            }
            a.bisect_decide(&dir, &s, Decision::Mark(verdict), c)
                .unwrap();
        }
        assert!(a.bisect_resume(&dir, c).unwrap().is_none());
        assert_eq!(id(&f, "HEAD"), bad);
    }
}
#[test]
fn external_bisect_stays_external() {
    let f = series();
    let c = &Cancel::default();
    f.git(&["bisect", "start", "--no-checkout", "HEAD", "HEAD~5"]);
    let log = fs::read(f.root.join(".git/BISECT_LOG")).unwrap();
    let a = catalog(&f);
    let ext = a.external_bisect(c).unwrap().unwrap();
    assert_eq!(ext.no_checkout, Some(id(&f, "BISECT_HEAD")));
    assert_eq!(ext.boundaries.len(), 2);
    assert!(
        a.bisect_plan(&id(&f, "HEAD~4"), &id(&f, "HEAD"), c)
            .is_err()
    );
    assert_eq!(fs::read(f.root.join(".git/BISECT_LOG")).unwrap(), log)
}
#[test]
fn merge_graph_and_repeated_skip() {
    let f = series();
    let good = id(&f, "HEAD~5");
    f.git(&["checkout", "-qb", "side", "HEAD~3"]);
    f.write("side", "branch");
    f.commit();
    let side = id(&f, "HEAD");
    f.git(&["checkout", "main"]);
    f.git(&["merge", "--no-edit", "side"]);
    let bad = id(&f, "HEAD");
    let a = catalog(&f);
    let c = &Cancel::default();
    let p = a.bisect_plan(&good, &bad, c).unwrap();
    assert!(p.remaining.contains(&side));
    let git =
        String::from_utf8(f.git(&["rev-list", "--bisect-all", &bad, "--not", &good])).unwrap();
    assert_eq!(
        p.remaining,
        git.lines()
            .map(|l| l.split_whitespace().next().unwrap())
            .collect::<Vec<_>>()
    );
    let dir = f.temp.path().join("sessions");
    a.bisect_decide(&dir, &p, Decision::Start, c).unwrap();
    let first = a.bisect_resume(&dir, c).unwrap().unwrap();
    a.bisect_decide(&dir, &first, Decision::Mark(Verdict::Skip), c)
        .unwrap();
    let next = a.bisect_resume(&dir, c).unwrap().unwrap();
    assert_ne!(first.focus(), next.focus());
    f.git(&["checkout", "--detach", &side]);
    assert!(
        a.bisect_decide(&dir, &next, Decision::Mark(Verdict::Good), c)
            .is_err()
    );
    assert!(catalog(&f).bisect_resume(&dir, c).is_err());
}
#[test]
fn immutable_cache_differential_and_cancellation() {
    let f = series();
    let a = catalog(&f);
    let c = &Cancel::default();
    let tip = id(&f, "HEAD");
    let mut cache = BlameCache::default();
    let b = cache
        .get(a.clone(), &tip, "a", Default::default(), c)
        .unwrap();
    assert!(Arc::ptr_eq(
        &b,
        &cache
            .get(a.clone(), &tip, "a", Default::default(), c)
            .unwrap()
    ));
    let raw = String::from_utf8(f.git(&["blame", "--line-porcelain", &tip, "--", "a"])).unwrap();
    assert_eq!(
        b.lines
            .iter()
            .map(|l| l.commit.as_deref().unwrap())
            .collect::<Vec<_>>(),
        raw.lines()
            .filter_map(|s| s.split_once(' '))
            .filter(|(h, _)| h.len() == 40)
            .map(|(v, _)| v)
            .collect::<Vec<_>>()
    );
    assert!(b.lines[1].previous.is_some());
    c.cancel();
    assert!(
        cache
            .get(a.clone(), &tip, "a", Default::default(), c)
            .is_err()
    );
    assert!(a.lineage(&tip, "a", c).is_err());
}
#[test]
fn unrelated_histories_hooks_and_dirty_files() {
    let f = series();
    let bad = id(&f, "HEAD");
    let good = id(&f, "HEAD~5");
    let c = &Cancel::default();
    f.git(&["checkout", "--orphan", "unrelated"]);
    f.commit();
    let other = id(&f, "HEAD");
    f.git(&["checkout", "main"]);
    let a = catalog(&f);
    assert!(a.bisect_plan(&other, &bad, c).is_err());
    let dir = f.temp.path().join("sessions");
    let plan = a.bisect_plan(&good, &bad, c).unwrap();
    a.bisect_decide(&dir, &plan, Decision::Start, c).unwrap();
    let s = a.bisect_resume(&dir, c).unwrap().unwrap();
    f.write("private", "manual");
    assert!(a.bisect_decide(&dir, &s, Decision::Checkout, c).is_err());
    assert_eq!(id(&f, "HEAD"), bad);
    let hooks = f.root.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    fs::write(hooks.join("post-checkout"), "exit 1").unwrap();
    assert!(catalog(&f).bisect_resume(&dir, c).is_err());
    assert_eq!(fs::read(f.root.join("private")).unwrap(), b"manual")
}
