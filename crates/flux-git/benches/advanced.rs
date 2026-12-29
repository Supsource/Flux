#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Repository, advanced::*, branches::Catalog};
use std::sync::Arc;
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
fn main() {
    let f = repo();
    let c = &Cancel::default();
    for i in 0..20 {
        f.write(format!("file{i}"), "contents")
    }
    for n in 0..3 {
        let a = catalog(&f);
        let r = match n {
            0 => Request::Save {
                message: String::new(),
                untracked: true,
            },
            1 => Request::Apply {
                id: id(&f, "refs/stash"),
                index: true,
                pop: false,
            },
            _ => Request::Drop(id(&f, "refs/stash")),
        };
        let t = std::time::Instant::now();
        let p = a.prepare(r, c).unwrap();
        let preview = t.elapsed();
        let t = std::time::Instant::now();
        a.execute(&p, c).unwrap();
        println!(
            "{} prepare {preview:?}, execute {:?}",
            p.request().label(),
            t.elapsed()
        );
    }
    let base = id(&f, "HEAD");
    f.commit();
    let source = id(&f, "HEAD");
    f.git(&["checkout", "-qb", "bench", &base]);
    for n in 0..4 {
        let a = catalog(&f);
        let r = match n {
            0 => Request::Pick(vec![source.clone()]),
            1 => Request::Revert(vec![id(&f, "HEAD")]),
            2 => Request::Mixed(source.clone()),
            _ => Request::Soft(base.clone()),
        };
        let t = std::time::Instant::now();
        let p = a.prepare(r, c).unwrap();
        let preview = t.elapsed();
        let t = std::time::Instant::now();
        a.execute(&p, c).unwrap();
        println!(
            "{} prepare {preview:?}, execute {:?}",
            p.request().label(),
            t.elapsed()
        );
    }
    let a = catalog(&f);
    let t = std::time::Instant::now();
    for _ in 0..100 {
        a.movements("HEAD", c).unwrap();
    }
    println!("100 HEAD reads {:?}", t.elapsed());
}
