mod support;
use Comparison::*;
use flux_git::{Cancel, Error, Options, Repository, diff::*};
use std::{collections::HashSet, fs, path::Path};
use support::Fixture;
fn inspect(f: &Fixture, name: &str, comparison: Comparison) -> ComparisonResult {
    let c = Cancel::default();
    let r = Repository::open(&f.root, &c).unwrap();
    let s = r.snapshot(13, Options::default(), &c).unwrap();
    r.compare(&s, Request::new(&s, name.into(), comparison, false), &c)
        .unwrap()
}
fn text(r: ComparisonResult) -> Text {
    match r.body {
        Body::Text(t) => t,
        b => panic!("{b:?}"),
    }
}
#[test]
fn three_endpoints_and_integrity() {
    let f = Fixture::new();
    let name = "source file.rs";
    f.write(name, "before\n");
    f.commit();
    f.write(name, "index\n");
    f.git(&["add", name]);
    f.write(name, "after\nnew\n");
    f.write(".gitattributes", "*.rs diff=local filter=local\n");
    for k in [
        "diff.local.command",
        "diff.local.textconv",
        "filter.local.clean",
        "filter.local.smudge",
        "diff.external",
    ] {
        f.git(&["config", k, "echo executed > marker"]);
    }
    let files = || {
        [
            name,
            ".git/HEAD",
            ".git/index",
            ".git/refs/heads/main",
            ".git/config",
        ]
        .map(|p| fs::read(f.root.join(p)).unwrap())
    };
    let before = files();
    let stamp = fs::metadata(&f.root).unwrap().modified().unwrap();
    for (mode, old, new) in [
        (Staged, "before\n", "index\n"),
        (Unstaged, "index\n", "after\nnew\n"),
        (Combined, "before\n", "after\nnew\n"),
    ] {
        let r = inspect(&f, name, mode);
        let t = text(r);
        assert_eq!(t.sources[0].text, old);
        assert_eq!(t.sources[1].text, new);
    }
    assert_eq!(files(), before);
    assert_eq!(stamp, fs::metadata(&f.root).unwrap().modified().unwrap());
    assert!(!f.root.join("marker").exists());
    f.write(name, "before\n");
    assert_eq!(text(inspect(&f, name, Combined)).added, 0)
}
#[test]
fn parity_and_hunks() {
    let f = Fixture::new();
    let src = (0..50)
        .map(|i| format!("let n = {i};\n"))
        .collect::<String>();
    f.write("example", &src);
    f.commit();
    f.git(&["checkout", "--detach", "-q"]);
    f.write(
        "example",
        src.replace("= 1;", "= 12;").replace("= 44;", "= 99;"),
    );
    let t = text(inspect(&f, "example", Unstaged));
    assert_eq!(
        f.git(&["diff", "--histogram", "--numstat"]),
        format!("{}\t{}\texample\n", t.added, t.removed).as_bytes()
    );
    for split in [true, false] {
        let rows = t.rows(split, 3, &HashSet::new());
        assert_eq!(
            rows.iter().filter(|r| matches!(r, Row::Header(_))).count(),
            2
        );
        let all = t.rows(split, usize::MAX, &HashSet::new());
        for side in 0..2 {
            let nums: Vec<_> = all
                .iter()
                .filter_map(|r| match r {
                    Row::Line(l) => l.number[side],
                    _ => None,
                })
                .collect();
            assert_eq!(nums, (0..50).collect::<Vec<_>>());
        }
    }
}
#[test]
fn paths_and_empty() {
    let f = Fixture::new();
    f.write("added", "");
    assert_eq!(text(inspect(&f, "added", Combined)).added, 0);
    f.write("added", "source\n");
    f.git(&["add", "added"]);
    assert_eq!(text(inspect(&f, "added", Staged)).added, 1);
    f.commit();
    f.git(&["mv", "added", "renamed"]);
    let r = inspect(&f, "renamed", Staged);
    assert_eq!(r.files[0].path, Path::new("added"));
    assert_eq!(r.files[0].id, r.files[1].id);
    f.write("renamed", "next");
    assert_eq!(
        text(inspect(&f, "renamed", Unstaged)).sources[0].text,
        "source\n"
    );
    fs::remove_file(f.root.join("renamed")).unwrap();
    assert_eq!(text(inspect(&f, "renamed", Combined)).removed, 1);
}
#[test]
fn text_boundaries() {
    let c = Cancel::default();
    let diff = |a: &str, b: &str, ignore| {
        let Body::Text(t) = compute(a.as_bytes().into(), b.as_bytes().into(), ignore, &c).unwrap()
        else {
            panic!()
        };
        t
    };
    let t = diff("\tlet âge=10;\r\n", "\tlet âge=11;\n", false);
    assert_eq!(t.sources[0].ending(), "CRLF");
    assert!(!t.inline[0].is_empty());
    assert_eq!(diff("a\n", "a", false).added, 1);
    assert_eq!(diff(" a\t b\n", "ab\n", true).added, 0);
    assert_eq!(diff(" a\t b\n", "ab\n", false).added, 1);
    assert_eq!(diff("x\nx\nx\n", "x\nx\n", false).removed, 1);
    assert!(matches!(
        compute(vec![0], vec![], false, &c),
        Ok(Body::Binary)
    ));
    assert!(matches!(
        compute(vec![255], vec![], false, &c),
        Ok(Body::UnsupportedEncoding)
    ));
    for (bytes, limit) in [
        (vec![1; MAX_BYTES + 1], Limit::Bytes),
        (vec![b'x'; MAX_LINE + 1], Limit::LongLine),
        (vec![b'\n'; MAX_LINES + 1], Limit::Lines),
    ] {
        assert!(matches!(compute(vec![],bytes,false,&c),Ok(Body::Limited(l))if l==limit))
    }
    let t = diff(
        "",
        "version https://git-lfs.github.com/spec/v1\noid sha256:123\nsize 2",
        false,
    );
    assert!(t.sources[1].lfs);
    c.cancel();
    assert!(matches!(
        compute(vec![], vec![], false, &c),
        Err(Error::Cancelled)
    ));
}
#[test]
fn images() {
    let c = Cancel::default();
    for (width, ok) in [(8, true), (4097, false)] {
        let mut output = std::io::Cursor::new(vec![]);
        image::RgbaImage::new(width, 2)
            .write_to(&mut output, image::ImageFormat::Png)
            .unwrap();
        let bytes = output.into_inner();
        assert_eq!(
            matches!(
                compute(vec![], bytes.clone(), false, &c),
                Ok(Body::Images(_))
            ),
            ok
        );
        assert!(matches!(
            compute(vec![], bytes[..10].to_vec(), false, &c),
            Ok(Body::Limited(Limit::Image))
        ));
    }
}
#[cfg(unix)]
#[test]
fn links_and_modes() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let f = Fixture::new();
    f.write("name", "text");
    f.commit();
    fs::set_permissions(f.root.join("name"), fs::Permissions::from_mode(0o755)).unwrap();
    let r = inspect(&f, "name", Combined);
    assert_eq!(r.files[1].mode, Some(0o100755));
    fs::remove_file(f.root.join("name")).unwrap();
    symlink("../outside", f.root.join("name")).unwrap();
    let r = inspect(&f, "name", Combined);
    assert_eq!(r.files[1].mode, Some(0o120000));
    assert_eq!(text(r).sources[1].text, "../outside");
    assert!(working_file(&f.root, Path::new("name")).is_err());
}
#[test]
fn highlight() {
    for (p, code) in [
        ("x.rs", "fn main() { let x = 12; }"),
        ("x.js", "const x = 'a'"),
        ("x.py", "def example():"),
        ("x.json", "{\"a\":42}"),
    ] {
        assert!(
            !syntax::highlight(Path::new(p), code, &Cancel::default())
                .unwrap()
                .is_empty(),
            "{p}"
        )
    }
}

#[test]
fn staged_deletion_and_recreation() {
    let f = Fixture::new();
    f.write("data", "before");
    f.commit();
    f.git(&["rm", "data"]);
    assert_eq!(text(inspect(&f, "data", Combined)).removed, 1);
    assert_eq!(text(inspect(&f, "data", Unstaged)).removed, 0);
    f.write("data", "recreated");
    assert_eq!(
        text(inspect(&f, "data", Combined)).sources[1].text,
        "recreated"
    );
}
#[test]
fn stale_snapshots_and_missing_objects() {
    let f = Fixture::new();
    f.write("data", "before");
    f.commit();
    f.write("data", "after");
    let c = Cancel::default();
    let repo = Repository::open(&f.root, &c).unwrap();
    let s = repo.snapshot(1, Options::default(), &c).unwrap();
    let mut req = Request::new(&s, "data".into(), Combined, false);
    req.generation += 1;
    assert!(matches!(repo.compare(&s, req, &c), Err(Error::Changed)));
    let oid = String::from_utf8(f.git(&["rev-parse", "HEAD:data"])).unwrap();
    let oid = oid.trim();
    fs::remove_file(f.root.join(".git/objects").join(&oid[..2]).join(&oid[2..])).unwrap();
    let r = Repository::open(&f.root, &c).unwrap();
    let req = Request::new(&s, "data".into(), Combined, false);
    assert!(matches!(
        r.compare(&s, req, &c).unwrap().body,
        Body::Unavailable
    ));
    let other = Fixture::new();
    let r = Repository::open(&other.root, &c).unwrap();
    assert!(matches!(
        r.compare(&s, Request::new(&s, "data".into(), Combined, false), &c),
        Err(Error::Changed)
    ));
}

#[test]
fn binary_signatures_and_link_ancestors() {
    let c = Cancel::default();
    assert!(matches!(
        compute(vec![], b"BMP header documentation".to_vec(), false, &c),
        Ok(Body::Text(_))
    ));
    assert!(matches!(
        compute(vec![3; 200], vec![], false, &c),
        Ok(Body::Binary)
    ));
    let f = Fixture::new();
    f.write("nested/content", "test");
    let r = Repository::open(&f.root, &c).unwrap();
    let s = r.snapshot(4, Options::default(), &c).unwrap();
    assert!(working_file(&f.root, Path::new("../outside")).is_err());
    let req = Request::new(&s, "nested/content".into(), Combined, false);
    fs::remove_file(f.root.join("nested/content")).unwrap();
    assert!(r.compare(&s, req.clone(), &c).is_err());
    #[cfg(unix)]
    {
        let other = Fixture::new();
        other.write("content", "outside");
        fs::remove_dir(f.root.join("nested")).unwrap();
        std::os::unix::fs::symlink(&other.root, f.root.join("nested")).unwrap();
        assert!(r.compare(&s, req, &c).is_err());
    }
}
