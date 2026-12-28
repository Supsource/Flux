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
    for n in [100, 1000, 10000] {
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
            writeln!(input,"commit refs/heads/topic/{i}\nmark :{i}\ncommitter Demo <demo@example.invalid> {} +0000\ndata {}\nWork {i}",1700000000+i,5+i.to_string().len()).unwrap();
            if i == 1 {
                writeln!(input, "from {}", id.trim()).unwrap()
            } else {
                writeln!(input, "from :{}", i - 1).unwrap()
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
        let inspect = || {
            let r = Repository::open(&f.root, c).unwrap();
            let s = r.snapshot(0, Default::default(), c).unwrap();
            Arc::new(Catalog::inspect(s.into(), c).unwrap())
        };
        println!("branches {n}");
        time("spawn", || f.git(&["version"]));
        time("refs", || {
            f.git(&["for-each-ref", "--format=%(refname)%00%(objectname)"])
        });
        time("subjects", || {
            f.git(&[
                "for-each-ref",
                "--format=%(refname)%00%(subject)%00%(authorname)",
            ])
        });
        let repo = time("discover", || Repository::open(&f.root, c).unwrap());
        time("snapshot", || {
            repo.snapshot(0, Default::default(), c).unwrap()
        });
        let b = time("catalog with snapshot", inspect);
        time("100 searches", || {
            for _ in 0..100 {
                std::hint::black_box(b.search("tp9", Filter::All));
            }
        });
        let last = format!("refs/heads/topic/{}", n - 1);
        time("linear comparison", || {
            b.compare("refs/heads/main", &last, false, c).unwrap()
        });
        if n != 1000 {
            continue;
        }
        let edit = |label: &str, r: &str, e| {
            let b = inspect();
            time(label, || b.apply(r, e, c).unwrap())
        };
        edit(
            "create",
            "refs/heads/main",
            Edit::Create {
                name: "example".into(),
                track: false,
                switch: false,
            },
        );
        edit("rename", "refs/heads/example", Edit::Rename("tmp".into()));
        edit("switch", "refs/heads/tmp", Edit::Switch);
        edit("return", "refs/heads/main", Edit::Switch);
        edit("delete", "refs/heads/tmp", Edit::Delete);
        let b = inspect();
        let p = time("ff preview", || {
            b.preview("refs/heads/topic/500", c).unwrap()
        });
        time("ff", || b.merge(&p, "", c).unwrap());
        f.write("local", "new");
        f.commit();
        let b = inspect();
        time("diverged comparison", || {
            b.compare("refs/heads/main", &last, true, c).unwrap()
        });
        let p = time("three way preview", || b.preview(&last, c).unwrap());
        time("merge", || b.merge(&p, "Combine", c).unwrap());
    }
}
