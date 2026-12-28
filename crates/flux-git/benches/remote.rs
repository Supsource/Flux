#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{
    Cancel, Repository,
    remote::{Operation, State},
};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Arc,
    time::Instant,
};
fn measure<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = f();
    println!("{label} {:?}", start.elapsed());
    value
}
fn main() {
    let c = Cancel::default();
    for count in [20, 10000] {
        println!("{count} commits");
        let f = support::Fixture::new();
        f.write("base", "initial");
        f.commit();
        f.git(&["init", "-q", "--bare", "-b", "main", "../team.git"]);
        f.git(&[
            "remote",
            "add",
            "team",
            f.root.parent().unwrap().join("team.git").to_str().unwrap(),
        ]);
        let snapshot = || {
            Arc::new(
                Repository::open(&f.root, &c)
                    .unwrap()
                    .snapshot(0, Default::default(), &c)
                    .unwrap(),
            )
        };
        let inspect = || State::inspect(snapshot(), &c).unwrap();
        let exec = |s: &State, op| s.execute("team", "main", op, None, &c, |_| {}).unwrap();
        let s = measure("local config and snapshot", inspect);
        measure("publish", || exec(&s, Operation::Publish { track: true }));
        let mut import = Command::new("git");
        import
            .current_dir(f.root.join("../team.git"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", f.temp.path())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        for k in ["SystemRoot", "TEMP", "TMP"] {
            if let Some(v) = std::env::var_os(k) {
                import.env(k, v);
            }
        }
        let mut child = import
            .args(["fast-import", "--quiet"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        for i in 0..count {
            writeln!(
                input,
                "commit refs/heads/main\ncommitter Demo <demo@example.invalid> {} +0000\ndata 1\nx",
                1700000000 + i
            )
            .unwrap();
            if i == 0 {
                writeln!(input, "from refs/heads/main^0").unwrap()
            }
            writeln!(input).unwrap();
        }
        drop(input);
        assert!(child.wait().unwrap().success());
        let s = inspect();
        measure("fetch", || {
            exec(
                &s,
                Operation::Fetch {
                    tags: false,
                    prune: false,
                },
            )
        });
        let snap = measure("post-fetch snapshot", snapshot);
        let state = measure("tracking + counts", || {
            State::inspect(snap.clone(), &c).unwrap()
        });
        measure("ten cached inspections", || {
            for _ in 0..10 {
                State::inspect_cached(snap.clone(), &c, Some(&state)).unwrap();
            }
        });
        measure("pull", || exec(&state, Operation::Pull));
        measure("post-pull", inspect);
        f.write("base", "changed");
        f.commit();
        let s = inspect();
        measure("push", || exec(&s, Operation::Push));
        measure("post-push", inspect);
    }
}
