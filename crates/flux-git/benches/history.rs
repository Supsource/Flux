#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Repository, branches::*};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Arc,
    time::Instant,
};
fn time<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let now = Instant::now();
    let result = f();
    println!("{name} {:?}", now.elapsed());
    result
}
fn main() {
    let c = &Cancel::default();
    let mut sizes = vec![1001, 10001, 100001];
    if std::env::var_os("FLUX_MILLION").is_some() {
        sizes.push(1000001)
    }
    for n in sizes {
        let f = support::Fixture::new();
        f.write("base", "initial");
        f.commit();
        f.git(&["config", "user.name", "Demo"]);
        f.git(&["config", "user.email", "qa@example.invalid"]);
        let id = String::from_utf8(f.git(&["rev-parse", "main"])).unwrap();
        let mut cmd = Command::new("git");
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", f.temp.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(&f.root);
        for k in ["SystemRoot", "TEMP", "TMP"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd
            .args(["fast-import", "--quiet"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        for i in 1..n {
            writeln!(input,"commit refs/heads/load\nmark :{i}\ncommitter Demo <demo@example.invalid> {} +0000\ndata {}\nWork {i}",1700000000+i-(i%7)*3,5+i.to_string().len()).unwrap();
            if i == 1 {
                writeln!(input, "from {}", id.trim()).unwrap()
            } else {
                writeln!(input, "from :{}", i - 1).unwrap()
            }
            if i > 4 && i % 10 == 0 {
                writeln!(input, "merge :{}", i - 3).unwrap();
            }
            writeln!(
                input,
                "M 100644 inline progress\ndata {}\n{i}\n",
                i.to_string().len()
            )
            .unwrap()
        }
        drop(input);
        assert!(child.wait().unwrap().success());

        use flux_git::history::*;
        println!("commits {n}");
        if std::env::var_os("FLUX_PROFILE").is_some() {
            for flag in ["--date-order", "--topo-order", "--topo-order"] {
                if flag == "--topo-order" && f.root.join(".git/objects/info/commit-graph").exists()
                {
                    println!("indexed")
                }
                time(flag, || {
                    f.git(&["rev-list", flag, "--max-count=128", "load"])
                });
                if flag == "--topo-order" && !f.root.join(".git/objects/info/commit-graph").exists()
                {
                    time("fixture index", || {
                        f.git(&["commit-graph", "write", "--reachable"])
                    });
                }
            }
        }
        let a = time("catalog", || {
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
        });
        let q = Query {
            scope: Scope::All,
            ..Default::default()
        };
        let mut w = time("start", || a.walk(&q, c).unwrap());
        let rows = time("first 128", || w.cursor.page(128).unwrap());
        let mut g = graph::Layout::default();
        time("layout 128", || {
            for r in &rows {
                std::hint::black_box(g.push(&r.id, &r.parents).unwrap());
            }
        });
        let mut count = rows.len();
        time("remaining traversal + layout", || {
            while w.cursor.more() {
                count += w.cursor.page(128).unwrap().len()
            }
        });
        assert_eq!(count, n);
        let d = time("detail", || a.detail(&rows[0].id, c).unwrap());
        time("tree", || a.directory(&d.tree, c).unwrap());
        time("jump", || a.jump(&rows[0].short, c).unwrap());
        let v = time("changed files", || a.changes(&rows[0].id, 0, c).unwrap());
        time("diff", || v.file(0, false, c).unwrap());
        time("8 repeat details", || {
            for _ in 0..8 {
                std::hint::black_box(a.detail(&rows[0].id, c).unwrap());
            }
        });
        time("absent message", || {
            a.walk(
                &Query {
                    message: "absent".into(),
                    ..q.clone()
                },
                c,
            )
            .unwrap()
            .cursor
            .page(128)
            .unwrap()
        });
        time("path 128", || {
            a.walk(
                &Query {
                    path: "progress".into(),
                    ..q
                },
                c,
            )
            .unwrap()
            .cursor
            .page(128)
            .unwrap()
        });
    }
}
