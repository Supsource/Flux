use flux_auth::collaboration::{Identity, Kind, Topic};
use std::{hint::black_box, time::Instant};

fn main() {
    let page = (1..=20)
        .map(|number| Topic {
            key: Identity {
                kind: Kind::Issue,
                repository: 1,
                number,
                node: format!("item{number}"),
                updated: "2026-01-01".into(),
            },
            title: "Preserve workspace selection".into(),
            body: "example ".repeat(128),
            author: "sam".into(),
            closed: false,
            locked: false,
            labels: vec!["bug".into()],
            assignees: vec![],
            milestone: None,
            milestone_number: None,
            created: None,
            category: None,
            comments: vec![],
            partial: false,
        })
        .collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&page).unwrap();
    let start = Instant::now();
    for _ in 0..10000 {
        let rows: Vec<Topic> = serde_json::from_slice(black_box(&bytes)).unwrap();
        for row in rows.iter().filter(|t| t.matches("label:bug workspace")) {
            black_box(row.suggestion());
        }
    }
    println!(
        "20 cached topics decode/filter/slug {:?} per page",
        start.elapsed() / 10000
    );
}
