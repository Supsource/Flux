#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{
    Cancel, Repository,
    branches::Catalog,
    history::{bisect::*, *},
};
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
fn measure<T>(title: &str, f: impl FnOnce() -> T) -> T {
    let now = std::time::Instant::now();
    let v = f();
    println!("{title} {:?}", now.elapsed());
    v
}
fn main() {
    let c = &Cancel::default();
    for n in [100, 2000, 12000] {
        let f = repo();
        let dir = f.temp.path().join("session");
        f.write("src/mod.rs", "pub mod sample;");
        let mut lines = String::new();
        for i in 0..n {
            lines.push_str(&format!("let line_{i} = {i};\n"))
        }
        f.write("code0.rs", &lines);
        f.commit();
        for j in 1..=4 {
            f.git(&["mv", &format!("code{}.rs", j - 1), &format!("code{j}.rs")]);
            f.commit();
            lines.push_str(&format!("// version {j}\n"));
            f.write(format!("code{j}.rs"), &lines);
            f.commit();
        }
        let a = catalog(&f);
        let head = id(&f, "HEAD");
        let good = id(&f, "HEAD~8");
        let path = "code4.rs";
        println!("{n} lines");
        let mut cache = BlameCache::default();
        let b = measure("committed", || {
            cache
                .get(a.clone(), &head, path, Default::default(), c)
                .unwrap()
        });
        measure("repeat", || {
            cache
                .get(a.clone(), &head, path, Default::default(), c)
                .unwrap()
        });
        measure("working", || {
            a.blame(&head, path, true, Default::default(), c).unwrap()
        });
        measure("group", || {
            std::hint::black_box(
                b.lines
                    .windows(2)
                    .filter(|p| p[0].commit != p[1].commit)
                    .count(),
            )
        });
        measure("follow", || a.lineage(&head, path, c).unwrap());
        for (label, content) in [
            ("directory", None),
            ("count", Some(Content::Occurrences("version".into()))),
            ("line", Some(Content::ChangedLines("version".into()))),
            ("range", Some(Content::Lines(1, 3))),
        ] {
            let q = Query {
                path: if content.is_some() {
                    path.into()
                } else {
                    "src".into()
                },
                content,
                ..Default::default()
            };
            measure(label, || a.walk(&q, c).unwrap().cursor.page(128).unwrap());
        }
        if n == 100 {
            let plan = measure("boundaries", || a.bisect_plan(&good, &head, c).unwrap());
            measure("start", || {
                a.bisect_decide(&dir, &plan, Decision::Start, c).unwrap()
            });
            let session = measure("resume + rank", || {
                a.bisect_resume(&dir, c).unwrap().unwrap()
            });
            measure("skip", || {
                a.bisect_decide(&dir, &session, Decision::Mark(Verdict::Skip), c)
                    .unwrap()
            });
            let s = a.bisect_resume(&dir, c).unwrap().unwrap();
            measure("checkout", || {
                a.bisect_decide(&dir, &s, Decision::Checkout, c).unwrap()
            });
            let a = catalog(&f);
            let s = a.bisect_resume(&dir, c).unwrap().unwrap();
            measure("restore", || {
                a.bisect_decide(&dir, &s, Decision::End, c).unwrap()
            });
        }
    }
}
