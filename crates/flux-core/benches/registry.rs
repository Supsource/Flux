use flux_core::registry::*;
use std::{hint::black_box, time::Instant};
fn main() {
    for n in [100, 1000, 10000] {
        let d = tempfile::tempdir().unwrap();
        let mut r = Registry::default();
        for i in 0..n {
            let p = d.path().join(format!("project-{i}"));
            let id = r.record(&p, &p.join(".git"), None).unwrap();
            if i >= 10 {
                r.close(id)
            }
        }
        let path = d.path().join("registry");
        std::fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
        let start = Instant::now();
        for _ in 0..20 {
            black_box(read(&path).unwrap());
        }
        let load = start.elapsed() / 20;
        let start = Instant::now();
        for _ in 0..20 {
            black_box(r.search("prj9", Sort::Recent, true));
        }
        println!("{n} load {load:?} search {:?}", start.elapsed() / 20)
    }
}
