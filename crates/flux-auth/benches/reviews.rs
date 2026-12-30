//! Synthetic REST data only. No credential storage or network.
use flux_auth::pulls::*;
use serde_json::json;
use std::{hint::black_box, time::Instant};
fn bench<T>(label: &str, n: u32, mut f: impl FnMut() -> T) {
    let start = Instant::now();
    for _ in 0..n {
        black_box(f());
    }
    println!("{label} mean {:?}", start.elapsed() / n)
}
fn main() {
    let tip = json!({"ref":"main","sha":"a".repeat(40),"repo":{"id":1,"full_name":"sample/demo"}});
    let pulls=serde_json::to_vec(&(1..=20).map(|n|json!({"id":n,"number":n,"title":"Preserve workspace order","body":"Example","state":"open","head":tip,"base":tip})).collect::<Vec<_>>()).unwrap();
    bench("20 summaries", 500, || {
        serde_json::from_slice::<Vec<Pull>>(&pulls).unwrap()
    });
    let list: Vec<Pull> = serde_json::from_slice(&pulls).unwrap();
    bench("20 revisions", 500, || {
        list.iter().map(Pull::revision).collect::<Vec<_>>()
    });
    for (name, value) in [
        (
            "commits",
            json!({"sha":"a".repeat(40),"commit":{"message":"Update fixture"}}),
        ),
        (
            "comments",
            json!({"id":42,"body":"Check this line","line":6,"path":"src/demo.rs","side":"RIGHT","in_reply_to_id":17}),
        ),
    ] {
        let page = serde_json::to_vec(&vec![value; 20]).unwrap();
        bench(name, 100, || {
            (0..10)
                .map(|_| serde_json::from_slice::<Vec<Item>>(&page).unwrap().len())
                .sum::<usize>()
        });
    }
    let file = File {
        filename: "a.rs".into(),
        previous_filename: None,
        status: "added".into(),
        additions: 2000,
        deletions: 0,
        patch: Some(format!(
            "@@ -0,0 +1,2000 @@\n{}",
            "+let value = 123;\n".repeat(2000)
        )),
    };
    bench("2000 lines + split alignment", 150, || {
        Patch::prepare(&file)
    });
    let patch = Patch::prepare(&file);
    bench("select 30 lines", 10000, || {
        file.selection(&patch.rows, 1, 100, 129)
    });
    let files=serde_json::to_vec(&vec![json!({"filename":"src/fixture.rs","status":"modified","additions":1,"deletions":0,"patch":"@@ -0,0 +1 @@\n+line"});20]).unwrap();
    bench("1000 files in 50 pages", 100, || {
        (0..50)
            .map(|_| serde_json::from_slice::<Vec<File>>(&files).unwrap().len())
            .sum::<usize>()
    });
}
