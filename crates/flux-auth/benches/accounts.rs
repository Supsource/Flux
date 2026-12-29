use flux_auth::*;
use flux_git::Cancel;
use std::{hint::black_box, time::Instant};
fn measure<T>(name: &str, count: u32, mut f: impl FnMut(u32) -> T) {
    let start = Instant::now();
    for i in 0..count {
        black_box(f(i));
    }
    println!("{name} mean {:?}", start.elapsed() / count);
}
fn main() {
    let dir = tempfile::tempdir().unwrap();
    let s = Service::new(dir.path().join("github-v1.json"));
    let a = Accounts {
        primary: Some(1),
        users: (1..=100)
            .map(|id| {
                (
                    id,
                    Account {
                        id,
                        login: format!("fixture{id}"),
                        name: None,
                        connected: 1,
                        verified: 1,
                    },
                )
            })
            .collect(),
    };
    std::fs::write(s.metadata_path(), serde_json::to_vec(&a).unwrap()).unwrap();
    measure("100 accounts", 1000, |_| load(s.metadata_path()).unwrap());
    measure("resolve", 100000, |i| {
        a.resolve(
            black_box("https://github.com/a/b.git"),
            None,
            Some(u64::from(i % 100) + 1),
            Some(1),
        )
        .unwrap()
    });
    measure("switch + persist", 100, |i| {
        s.execute(
            Action::Default(u64::from(i) + 1),
            &Cancel::default(),
            |_| {},
        )
        .unwrap()
    });
    let pages: Vec<_> = (0..333)
        .map(|i| {
            format!(
                "[{}]",
                (0..30)
                    .map(|j| format!(
                        r#"{{"id":1{0},"owner":{{"id":2,"login":"demo","type":"User"}},"archived":false,"fork":false,"disabled":false,"full_name":"demo/project{0}","private":false}}"#,
                        30 * i + j
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect();
    let parse = || {
        pages
            .iter()
            .flat_map(|p| page_data(p.as_bytes()).unwrap())
            .collect::<Vec<_>>()
    };
    measure("parse 333 pages", 50, |_| parse());
    let repos = parse();
    measure("search 9990", 100, |_| {
        repos
            .iter()
            .filter(|r| r.matches(black_box("project9")))
            .count()
    })
}
