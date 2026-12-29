#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Repository, conflict::*};
use std::{path::Path, sync::Arc};
use support::Fixture;
fn conflict() -> Fixture {
    let f = Fixture::new();
    f.git(&["config", "user.name", "Tester"]);
    f.git(&["config", "user.email", "qa@example.invalid"]);
    f.write("a", "before\nbase\nafter\n");
    f.commit();
    f.git(&["checkout", "-qb", "topic"]);
    f.write("a", "before\ntheirs\nafter\n");
    f.commit();
    f.git(&["checkout", "main"]);
    f.write("a", "before\nours\nafter\n");
    f.commit();
    assert_eq!(f.run(&["merge", "topic"]).status.code(), Some(1));
    f
}
fn workspace(f: &Fixture) -> Arc<Workspace> {
    let c = &Cancel::default();
    let s = Repository::open(&f.root, c)
        .unwrap()
        .snapshot(0, Default::default(), c)
        .unwrap();
    Arc::new(Workspace::inspect(s.into(), c).unwrap())
}
fn main() {
    use std::time::Instant;
    let f = conflict();
    let c = &Cancel::default();
    let now = Instant::now();
    let w = workspace(&f);
    println!("snapshot + inspect {:?}", now.elapsed());
    let now = Instant::now();
    let doc = w.open(Path::new("a"), c).unwrap();
    println!("stage reads and comparison {:?}", now.elapsed());
    let r = &doc.regions()[0];
    let text = format!(
        "{}{}",
        "unchanged line\n".repeat(950),
        std::str::from_utf8(doc.working().unwrap()).unwrap()
    );
    let now = Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(r.apply(&text, Choice::Both).unwrap());
    }
    println!("1000 block edits, {} bytes {:?}", text.len(), now.elapsed());
    f.write("a", "resolved");
    let doc = w.open(Path::new("a"), c).unwrap();
    let now = Instant::now();
    doc.publish(Resolution::Working, Action::Stage, f.temp.path(), c)
        .unwrap();
    println!("stage and verify {:?}", now.elapsed());
}
