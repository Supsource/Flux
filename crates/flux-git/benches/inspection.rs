#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Options, Repository, discover};
use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut run: impl FnMut() -> T) {
    let mut times = Vec::new();
    for _ in 0..8 {
        let start = Instant::now();
        drop(black_box(run()));
        times.push(start.elapsed().as_secs_f64() * 1000.);
    }
    times[1..].sort_by(f64::total_cmp);
    println!(
        "{label:22} first {:8.3} ms   warm median {:8.3} ms",
        times[0], times[4]
    );
}
fn main() {
    switching();
    for n in [250, 5000] {
        let f = support::Fixture::new();
        let c = Cancel::default();
        for i in 0..n {
            f.write(
                format!("src/{:03}/{i}.rs", i / 100),
                format!("// file {i}\n"),
            )
        }
        f.write(".gitignore", "build/\n");
        f.commit();
        for i in 0..n {
            f.write(format!("build/{i}"), "ignored")
        }
        println!("{n} tracked, {n} ignored");
        measure("discover", || {
            discover(&f.root.join("src/000"), &c).unwrap()
        });
        measure("open", || Repository::open(&f.root, &c).unwrap());
        let r = Repository::open(&f.root, &c).unwrap();
        let compare = |label: &str| {
            measure(&format!("native {label}"), || {
                r.status(Options::default(), &c).unwrap()
            });
            measure(&format!("git {label}"), || {
                f.git(&["status", "--porcelain=v1", "-z", "-uall", "--renames"])
            });
        };
        compare("clean");
        f.write("src/000/0.rs", "// changed\n");
        compare("dirty");
        let initial = r.snapshot(0, Options::default(), &c).unwrap();
        measure("refresh files", || {
            r.refresh_files(&initial, 1, Options::default(), &c)
                .unwrap()
        });
        for i in 0..n {
            f.write(format!("new/{i}"), "contents")
        }
        compare("enumerate");
    }
}

fn switching() {
    let fixtures: Vec<_> = (0..5)
        .map(|_| {
            let f = support::Fixture::new();
            for i in 0..100 {
                f.write(format!("file-{i}"), "tracked")
            }
            f.commit();
            f
        })
        .collect();
    let cancel = Cancel::default();
    measure("five activations", || {
        for f in &fixtures {
            let repo = Repository::open(&f.root, &cancel).unwrap();
            let watcher = flux_git::Monitor::start(repo.location()).unwrap();
            black_box(repo.snapshot(1, Options::default(), &cancel).unwrap());
            drop(watcher)
        }
    })
}
