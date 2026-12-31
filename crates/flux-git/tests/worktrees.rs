mod support;
use flux_git::{Cancel, Repository, worktrees::*};
use std::{fs, path::Path};
use support::Fixture;
fn family(root: &Path) -> Family {
    let c = Cancel::default();
    Family::discover(
        Repository::open(root, &c)
            .unwrap()
            .snapshot(1, Default::default(), &c)
            .unwrap()
            .into(),
        &c,
    )
    .unwrap()
}
fn init() -> Fixture {
    let f = Fixture::new();
    f.write("a", "one");
    f.write(".gitignore", "private\n");
    f.commit();
    f
}
fn add(f: &Fixture, s: Source) -> Intent {
    Intent::Add {
        destination: f.root.with_file_name("other tree"),
        source: s,
        commit: String::from_utf8(f.git(&["rev-parse", "HEAD"]))
            .unwrap()
            .trim()
            .to_string(),
    }
}
fn run(f: &Fixture, p: &Path, a: Intent) {
    let g = family(&f.root);
    let c = Cancel::default();
    let plan = g.prepare(p, a, &c).unwrap();
    g.apply(&plan, &c).unwrap();
}
#[test]
fn lifecycle() {
    let f = init();
    let root = &f.root;
    let index = fs::read(root.join(".git/index")).unwrap();
    let other = root.with_file_name("other tree");
    run(&f, root, add(&f, Source::New("topic".into())));
    assert_eq!(family(&other).id(), family(root).id());
    assert_eq!(family(&other).active(), other);
    run(&f, &other, Intent::Lock("offline".into()));
    let c = Cancel::default();
    assert_eq!(
        family(root).prepare(&other, Intent::Remove, &c),
        Err(Issue::Locked)
    );
    run(&f, &other, Intent::Unlock);
    let moved = root.with_file_name("moved");
    run(&f, &other, Intent::Move(moved.clone()));
    run(&f, &moved, Intent::Remove);
    assert_eq!(
        f.git(&["rev-parse", "topic"]),
        f.git(&["rev-parse", "HEAD"])
    );
    run(&f, root, add(&f, Source::Existing("topic".into())));
    assert_eq!(index, fs::read(root.join(".git/index")).unwrap());
}
#[test]
fn protect_files() {
    let f = init();
    let root = &f.root;
    let p = root.with_file_name("external");
    f.git(&["worktree", "add", "-qb", "topic", p.to_str().unwrap()]);
    let g = family(root);
    let c = Cancel::default();
    let plan = g.prepare(&p, Intent::Remove, &c).unwrap();
    for name in ["private", "untracked"] {
        fs::write(p.join(name), "keep").unwrap();
        assert!(g.apply(&plan, &c).is_err());
        assert_eq!(fs::read(p.join(name)).unwrap(), b"keep");
        fs::remove_file(p.join(name)).unwrap();
    }
    fs::create_dir(p.join("empty")).unwrap();
    assert!(g.apply(&plan, &c).is_err());
    fs::remove_dir(p.join("empty")).unwrap();
    f.git(&[
        "-C",
        p.to_str().unwrap(),
        "update-index",
        "--skip-worktree",
        "a",
    ]);
    fs::write(p.join("a"), "new").unwrap();
    assert!(g.prepare(&p, Intent::Remove, &c).is_err());
    fs::rename(&p, root.with_file_name("elsewhere")).unwrap();
    assert!(family(root).entries()[1].prunable.is_some());
    assert!(g.apply(&plan, &c).is_err());
}
#[test]
fn stale_and_occupied() {
    let f = init();
    let g = family(&f.root);
    let c = Cancel::default();
    assert_eq!(
        g.prepare(&f.root, add(&f, Source::Existing("main".into())), &c),
        Err(Issue::Occupied)
    );
    let a = add(&f, Source::Detached);
    let plan = g.prepare(&f.root, a, &c).unwrap();
    fs::create_dir(plan.destination()).unwrap();
    assert!(g.apply(&plan, &c).is_err());
    fs::remove_dir(plan.destination()).unwrap();
    g.apply(&plan, &c).unwrap();
    assert!(family(&f.root).entries()[1].branch.is_none());
    c.cancel();
    assert!(g.inspect(&f.root, &c).is_err());
}
#[test]
fn externally_moved_requires_matching_backlink() {
    let f = init();
    let root = &f.root;
    let old = root.with_file_name("linked");
    let new = root.with_file_name("manually moved");
    f.git(&["worktree", "add", "-qb", "feature", old.to_str().unwrap()]);
    fs::write(old.join("extra"), b"keep").unwrap();
    fs::rename(&old, &new).unwrap();
    let g = family(root);
    let c = Cancel::default();
    assert!(g.prepare(&old, Intent::Repair(root.clone()), &c).is_err());
    let plan = g.prepare(&old, Intent::Repair(new.clone()), &c).unwrap();
    g.apply(&plan, &c).unwrap();
    assert_eq!(fs::read(new.join("extra")).unwrap(), b"keep");
    assert_eq!(family(&new).entries()[1].root, new);
}
#[test]
fn refuse_untrusted_or_nested_destinations_and_hooks() {
    let f = init();
    let g = family(&f.root);
    let c = Cancel::default();
    for dst in [
        f.root.join("child"),
        f.root.with_file_name(".git"),
        f.root.with_file_name("missing").join("child"),
        "relative".into(),
    ] {
        let mut a = add(&f, Source::Detached);
        if let Intent::Add { destination, .. } = &mut a {
            *destination = dst
        }
        assert!(g.prepare(&f.root, a, &c).is_err());
    }
    #[cfg(unix)]
    {
        let link = f.root.with_file_name("symlink");
        std::os::unix::fs::symlink(f.root.parent().unwrap(), &link).unwrap();
        let mut a = add(&f, Source::Detached);
        if let Intent::Add { destination, .. } = &mut a {
            *destination = link.join("new")
        }
        assert!(g.prepare(&f.root, a, &c).is_err());
    }
    let plan = g.prepare(&f.root, add(&f, Source::Detached), &c).unwrap();
    f.write(".git/hooks/post-checkout", "exit 1");
    assert!(g.apply(&plan, &c).is_err());
    assert!(!plan.destination().exists())
}
#[test]
fn stale_branch_and_changed_index_never_publish() {
    let f = init();
    let c = Cancel::default();
    f.git(&["branch", "old"]);
    f.write("b", "new");
    f.commit();
    let g = family(&f.root);
    let mut a = add(&f, Source::Existing("old".into()));
    if let Intent::Add { commit, .. } = &mut a {
        *commit = String::from_utf8(f.git(&["rev-parse", "old"]))
            .unwrap()
            .trim()
            .into();
    }
    let plan = g.prepare(&f.root, a, &c).unwrap();
    f.git(&["branch", "-f", "old", "HEAD"]);
    assert!(g.apply(&plan, &c).is_err());
    assert!(!plan.destination().exists());
    run(&f, &f.root, add(&f, Source::Existing("old".into())));
    let other = plan.destination();
    let g = family(&f.root);
    let remove = g.prepare(other, Intent::Remove, &c).unwrap();
    fs::write(other.join("a"), "staged").unwrap();
    f.git(&["-C", other.to_str().unwrap(), "add", "a"]);
    assert!(g.apply(&remove, &c).is_err());
    assert_eq!(
        f.git(&["-C", other.to_str().unwrap(), "show", ":a"]),
        b"staged"
    );
    assert_eq!(f.git(&["show", ":a"]), b"one");
    assert!(g.prepare(&f.root, Intent::Remove, &c).is_err())
}
#[test]
fn shared_commit_never_caches_tags_or_status() {
    let f = init();
    let c = Cancel::default();
    let cache = flux_git::history::CommitCache::default();
    let id = String::from_utf8(f.git(&["rev-parse", "HEAD"])).unwrap();
    let id = id.trim();
    let detail = |path: &Path| {
        let snap = Repository::open(path, &c)
            .unwrap()
            .snapshot(1, Default::default(), &c)
            .unwrap();
        flux_git::branches::Catalog::inspect(snap.into(), &c)
            .unwrap()
            .cached_detail(id, &c, &cache)
            .unwrap()
    };
    let before = detail(&f.root);
    assert!(before.tags.is_empty());
    f.git(&["tag", "release"]);
    f.git(&["worktree", "add", "-q", "--detach", "../preview", "HEAD"]);
    let other = f.root.with_file_name("preview");
    fs::write(other.join("a"), "edited").unwrap();
    let next = detail(&other);
    assert_eq!(before.message, next.message);
    assert_eq!(next.tags[0].name, "release");
    let g = family(&f.root);
    assert!(g.inspect(&f.root, &c).unwrap().summary.clean());
    assert_eq!(g.inspect(&other, &c).unwrap().summary.unstaged, 1);
}
