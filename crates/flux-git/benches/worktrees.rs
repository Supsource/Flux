#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Repository, worktrees::Family};
use std::{sync::Arc, time::Instant};
fn main() {
    let f = support::Fixture::new();
    f.write("tracked", "sample");
    f.commit();
    let c = Cancel::default();
    let s = Arc::new(
        Repository::open(&f.root, &c)
            .unwrap()
            .snapshot(0, Default::default(), &c)
            .unwrap(),
    );
    let id = s.metadata.head.commit().unwrap().id.0.clone();
    let cache = flux_git::history::CommitCache::default();
    let cat = flux_git::branches::Catalog::inspect(s.clone(), &c).unwrap();
    for warm in [false, true] {
        let start = Instant::now();
        for _ in 0..100 {
            if warm {
                cat.cached_detail(&id, &c, &cache).unwrap();
            } else {
                cat.detail(&id, &c).unwrap();
            }
        }
        println!("commit preview cache {warm}: {:?}", start.elapsed() / 100);
    }
    let dest = f.root.with_file_name("benchmark");
    use flux_git::worktrees::{Intent, Source};
    for (target, action) in [
        (
            &f.root,
            Intent::Add {
                destination: dest.clone(),
                source: Source::New("bench".into()),
                commit: id,
            },
        ),
        (&dest, Intent::Move(f.root.with_file_name("moved"))),
        (&f.root.with_file_name("moved"), Intent::Remove),
    ] {
        let family = Family::discover(s.clone(), &c).unwrap();
        let start = Instant::now();
        let r = family.prepare(target, action, &c).unwrap();
        let review = start.elapsed();
        let start = Instant::now();
        family.apply(&r, &c).unwrap();
        println!("review {review:?}, apply {:?}", start.elapsed());
    }
    for i in 0..=100 {
        if i > 0 {
            f.git(&[
                "worktree",
                "add",
                "-q",
                "--detach",
                &format!("../checkout-{i}"),
                "HEAD",
            ]);
        }
        if [0, 10, 50, 100].contains(&i) {
            let start = Instant::now();
            for _ in 0..5 {
                assert_eq!(
                    Family::discover(s.clone(), &c).unwrap().entries().len(),
                    i + 1
                );
            }
            let list = start.elapsed() / 5;
            let g = Family::discover(s.clone(), &c).unwrap();
            let start = Instant::now();
            for _ in 0..5 {
                g.inspect(&g.entries()[i].root, &c).unwrap();
            }
            println!(
                "{} members: list {list:?}, inspect one {:?}",
                i + 1,
                start.elapsed() / 5
            );
        }
    }
}
