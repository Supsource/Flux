#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Repository, advanced::stacks::*};
use std::time::Instant;
fn main() {
    let f = support::Fixture::new();
    f.git(&["config", "user.name", "Fixture"]);
    f.git(&["config", "user.email", "test@example.invalid"]);
    f.write("base", "root");
    f.commit();
    for i in 0..8 {
        let name = format!("topic{i}");
        f.git(&["switch", "-qc", &name]);
        f.write(&name, "change");
        f.commit()
    }
    f.git(&["switch", "-q", "main"]);
    f.write("new", "new");
    f.commit();
    let c = Cancel::default();
    let snap = std::sync::Arc::new(
        Repository::open(&f.root, &c)
            .unwrap()
            .snapshot(0, Default::default(), &c)
            .unwrap(),
    );
    let open = || Workspace::open(snap.clone(), &f.root.with_file_name("stacks"), &c).unwrap();
    for e in std::iter::once(Edit::Create {
        name: "Series".into(),
        base: "refs/heads/main".into(),
    })
    .chain((0..8).map(|index| Edit::Adopt {
        branch: format!("refs/heads/topic{index}"),
        index,
    })) {
        let w = open();
        w.accept(&w.propose(1, e, &c).unwrap(), &c).unwrap()
    }
    let start = Instant::now();
    let w = open();
    let load = start.elapsed();
    let start = Instant::now();
    assert_eq!(w.health(1, &c).unwrap().len(), 8);
    let health = start.elapsed();
    let start = Instant::now();
    let p = w.preview(&w.draft(1, Order::From(0)).unwrap(), &c).unwrap();
    let preview = start.elapsed();
    let start = Instant::now();
    w.publish(&p, &c).unwrap();
    println!(
        "8 branches: open {load:?}, health {health:?}, preview {preview:?}, publication {:?}",
        start.elapsed()
    );
}
