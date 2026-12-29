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
    use std::time::Instant;
    for count in [2, 8, 16] {
        let f = repo();
        let c = &Cancel::default();
        for i in 0..count {
            f.write(format!("item-{i}"), "content");
            f.commit()
        }
        let a = catalog(&f);
        let first = id(&f, &format!("HEAD~{}", count - 1));
        let now = Instant::now();
        let mut r = a.rebase(&first, c).unwrap();
        let range = now.elapsed();
        r.rows.reverse();
        r.rows[0].action = Instruction::Reword;
        r.rows[0].message = "Updated".into();
        let now = Instant::now();
        let p = a.prepare(r.request(), c).unwrap();
        let preview = now.elapsed();
        let now = Instant::now();
        let dir = f.temp.path().join("checkpoints");
        a.store_checkpoint(&dir, a.checkpoint(r, 0, 0, None).unwrap(), false)
            .unwrap();
        a.resume(&dir).unwrap().unwrap();
        let save = now.elapsed();
        let now = Instant::now();
        let tip = a.execute(&p, c).unwrap().tip;
        let publish = now.elapsed();
        assert_eq!(id(&f, "HEAD"), tip);
        println!(
            "{count} commits · range {range:?} · preview {preview:?} · checkpoint roundtrip {save:?} · publication {publish:?}"
        );
    }
}
