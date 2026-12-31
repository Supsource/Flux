#[path = "../../flux-git/tests/support/mod.rs"]
mod support;
use flux_git::{
    Cancel, Repository,
    advanced::stacks::{Edit, Workspace},
};
use std::time::Instant;
fn main() {
    for members in [8, 16] {
        run(members);
    }
}
fn run(members: usize) {
    let f = support::Fixture::new();
    f.write("start", "start");
    f.commit();
    for i in 0..members {
        let name = format!("part{i}");
        f.git(&["switch", "-qc", &name]);
        f.write(&name, "content");
        f.commit()
    }
    let c = Cancel::default();
    let snap = std::sync::Arc::new(
        Repository::open(&f.root, &c)
            .unwrap()
            .snapshot(0, Default::default(), &c)
            .unwrap(),
    );
    let open = || Workspace::open(snap.clone(), &f.root.with_file_name("stack"), &c).unwrap();
    for edit in std::iter::once(Edit::Create {
        name: "Atlas".into(),
        base: "refs/heads/main".into(),
    })
    .chain((0..members).map(|index| Edit::Adopt {
        index,
        branch: format!("refs/heads/part{index}"),
    })) {
        let w = open();
        w.accept(&w.propose(1, edit, &c).unwrap(), &c).unwrap()
    }
    let w = open();
    for scene in [1, 2, 4, 7] {
        let start = Instant::now();
        let r = flux_auth::pulls::stacks::fixture::inspect(&w, 1, scene, &c).unwrap();
        assert_eq!(r.rows().len(), members);
        println!(
            "{members} members, simulated scenario {scene}: {:?}",
            start.elapsed()
        )
    }
}
