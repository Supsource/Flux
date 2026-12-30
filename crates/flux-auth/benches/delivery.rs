use flux_auth::delivery::{Draft, log_lines};
use std::{hint::black_box, time::Instant};
fn main() {
    let lines =
        "2026-11-19T14:21:00Z  \x1b[31m##[error] sample test failure in src/lib.rs\x1b[0m\n"
            .repeat(50000);
    let start = Instant::now();
    for _ in 0..20 {
        let rows = log_lines(black_box(lines.as_bytes())).unwrap();
        black_box(rows.iter().filter(|s| s.contains("failure")).count());
    }
    println!("50k lines sanitize and match {:?}", start.elapsed() / 20);
    let mut draft = Draft::default();
    draft.notes = "release notes\n".repeat(2000);
    let bytes = serde_json::to_vec(&draft).unwrap();
    let start = Instant::now();
    for _ in 0..10000 {
        black_box(serde_json::from_slice::<Draft>(black_box(&bytes)).unwrap());
    }
    println!("28k note draft decode {:?}", start.elapsed() / 10000);
}
