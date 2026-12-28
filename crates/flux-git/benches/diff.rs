#[path = "../tests/support/mod.rs"]
mod support;
use flux_git::{Cancel, Options, Repository, diff::*};
use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut run: impl FnMut() -> T) {
    let mut times = Vec::new();
    for _ in 0..8 {
        let start = Instant::now();
        drop(black_box(run()));
        times.push(start.elapsed().as_secs_f64() * 1000.);
    }
    times[1..].sort_by(f64::total_cmp);
    println!(
        "{label:22} first {:8.3} ms   warm median {:8.3} ms",
        times[0], times[4]
    );
}
fn main() {
    let c = Cancel::default();
    for n in [50, 2500, 50000] {
        let a = (0..n)
            .map(|i| format!("let value = compute({i});\n"))
            .collect::<String>();
        let b = a.replace("7);", "8);");
        measure(&format!("{n} compute"), || {
            compute(a.as_bytes().into(), b.as_bytes().into(), false, &c).unwrap()
        });
        if n == 2500 {
            measure("highlight rust", || {
                syntax::highlight("file.rs".as_ref(), &a, &c).unwrap()
            });
            measure("replacement", || {
                compute(
                    a.as_bytes().into(),
                    a.replace("compute", "prepare").into_bytes(),
                    false,
                    &c,
                )
                .unwrap()
            });
            let f = support::Fixture::new();
            f.write("file.rs", &a);
            f.commit();
            f.write("file.rs", &b);
            let repo = Repository::open(&f.root, &c).unwrap();
            let s = repo.snapshot(1, Options::default(), &c).unwrap();
            let load = || {
                repo.compare(
                    &s,
                    Request::new(&s, "file.rs".into(), Comparison::Combined, false),
                    &c,
                )
                .unwrap()
            };
            measure("load and compare", load);
            measure("git process + output", || {
                f.git(&[
                    "diff",
                    "HEAD",
                    "--histogram",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--",
                    "file.rs",
                ])
            });
            measure("worktree read", || {
                std::fs::read(f.root.join("file.rs")).unwrap()
            });
        }
        let Body::Text(t) = compute(a.into_bytes(), b.into_bytes(), false, &c).unwrap() else {
            panic!()
        };
        for split in [false, true] {
            measure(
                if split {
                    "cached split rows"
                } else {
                    "cached inline rows"
                },
                || t.rows(split, 3, &Default::default()),
            );
        }
    }
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::new(1024, 768)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    measure("PNG pair", || {
        compute(png.get_ref().clone(), png.get_ref().clone(), false, &c).unwrap()
    });
    let src = include_str!("../src/diff/text.rs");
    measure("source + intraline", || {
        compute(
            src.as_bytes().into(),
            src.replace("line", "row").into_bytes(),
            false,
            &c,
        )
        .unwrap()
    });
}
