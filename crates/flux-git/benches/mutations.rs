#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{
    Cancel, Repository, Snapshot,
    diff::{Comparison, Request},
    mutation::*,
};
use std::{sync::Arc, time::Instant};
fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let v = f();
    println!("{label}: {:.3} ms", start.elapsed().as_secs_f64() * 1000.);
    v
}
fn main() {
    let c = Cancel::default();
    for n in [1, 100, 1000, 5000] {
        let f = support::Fixture::new();
        let paths = (0..n)
            .map(|i| format!("src/{i}.txt").into())
            .collect::<Vec<std::path::PathBuf>>();
        for p in &paths {
            f.write(p, "one\ntwo\nthree\n")
        }
        f.commit();
        for p in &paths {
            f.write(p, "one\nchanged\nthree\n")
        }
        let snap = || -> Arc<Snapshot> {
            Arc::new(
                Repository::open(&f.root, &c)
                    .unwrap()
                    .snapshot(1, Default::default(), &c)
                    .unwrap(),
            )
        };
        let op = |s, d| {
            Files::prepare(s, d, paths.clone(), None, &c)
                .unwrap()
                .execute(&c)
                .result
                .unwrap()
        };
        println!("{n} files");
        let s = snap();
        time("stage", || op(s, Direction::Stage));
        let s = time("refresh", snap);
        time("unstage", || op(s, Direction::Unstage));
        time("Git add", || f.git(&["add", "-A"]));
        time("Git restore staged", || {
            f.git(&["restore", "--staged", "."])
        });
        if n != 1 {
            continue;
        }
        let git = flux_git::cli::Git::discover().unwrap();
        time("five supervised probes", || {
            for _ in 0..5 {
                git.version(&f.root, &c, std::time::Duration::from_secs(5))
                    .unwrap();
            }
        });
        time("warm stage", || op(snap(), Direction::Stage));
        op(snap(), Direction::Unstage);
        for (label, marks) in [("line", vec![(1, 1)]), ("hunk", vec![(0, 1), (1, 1)])] {
            let s = snap();
            let d = Repository::open(&f.root, &c)
                .unwrap()
                .compare(
                    &s,
                    Request::new(&s, paths[0].clone(), Comparison::Unstaged, false),
                    &c,
                )
                .unwrap();
            time(label, || {
                Partial::prepare(s, &d, marks.into_iter().collect(), &c)
                    .unwrap()
                    .execute(&c)
                    .result
                    .unwrap()
            });
            if label == "line" {
                op(snap(), Direction::Unstage);
            }
        }
        configure(
            &snap(),
            Person {
                name: "Test".into(),
                email: "test@example.invalid".into(),
            },
            &c,
        )
        .result
        .unwrap();
        for amend in [false, true] {
            let s = snap();
            let info = CommitInfo::read(&s, &c).unwrap();
            let label = if amend { "amend" } else { "commit" };
            time(label, || {
                CommitPlan::new(s, info, label, "", amend)
                    .unwrap()
                    .execute(&c)
                    .result
                    .unwrap()
            });
        }
    }
}
