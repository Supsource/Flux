use super::{Action::*, Body, Cancel, Comparison, Projection, Shell, Theme, diff, export};
use crate::{Session, repository::support::Fixture};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use std::{path::Path, sync::Arc};
#[test]
fn folded_search_wrap_copy() {
    let Body::Text(t) = diff::compute(
        b"\tOLD\r\ncontext\nfolded\n".to_vec(),
        "\told 🌻 longer line\r\ncontext\nfolded\n"
            .as_bytes()
            .to_vec(),
        false,
        &Cancel::default(),
    )
    .unwrap() else {
        panic!()
    };
    let project = |q: &str, exact, split| {
        Projection {
            cols: 8,
            split,
            context: 1,
            gaps: Default::default(),
            query: q.into(),
            exact,
        }
        .build(&t, &Cancel::default())
        .unwrap()
    };
    assert_eq!(project("old", false, false).hits.len(), 2);
    assert_eq!(project("old", true, true).hits.len(), 1);
    assert!(project("folded", false, true).hits.is_empty());
    let layout = project("🌻", true, true);
    assert_eq!(layout.hits.len(), 1);
    let s = layout
        .rows
        .iter()
        .filter_map(|v| v.parts[1].clone())
        .map(|r| &t.sources[1].text[r])
        .collect::<String>();
    assert_eq!(s, "\told 🌻 longer linecontext");
    let copy = export(&t, 1, &Default::default(), Some(0));
    assert!(copy.contains("-\tOLD\r\n+\told 🌻 longer line\r\n"));
    assert!(!copy.contains("folded"));
}
#[gpui::test]
fn review_interactions(cx: &mut TestAppContext) {
    let a = Fixture::new();
    let b = Fixture::new();
    a.write("a.rs", "fn old() {}\n");
    a.commit();
    a.write("a.rs", "fn staged() {}\n");
    a.git(&["add", "a.rs"]);
    a.write("a.rs", "fn latest() {}\n");
    a.write("dir/b", "sample\n".repeat(30_000));
    b.write("only", "other");
    cx.update(|cx| {
        cx.set_global(Session::default());
        cx.set_global(Theme::new(true));
        cx.set_reduce_motion(true)
    });
    let (v, cx) = cx.add_window_view(Shell::new);
    cx.simulate_resize(size(px(1250.), px(780.)));
    cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(a.root.clone(), cx)));
    cx.run_until_parked();
    let act = |a, cx: &mut VisualTestContext| {
        cx.update(|w, cx| v.update(cx, |s, cx| s.review_action(a, w, cx)));
        cx.run_until_parked()
    };
    let doc = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.read(cx).review.cache.doc.clone().unwrap())
    };
    assert_eq!(doc(cx).text().unwrap().sources[1].text, "fn latest() {}\n");
    let bounds = cx.debug_bounds("source-2-1").unwrap();
    let start = bounds.origin + point(px(1.), px(6.));
    let end = start + point(px(55.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    cx.update(|_, cx| {
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(copied.starts_with("fn "));
    });
    act(Compare(Comparison::Staged), cx);
    let staged = doc(cx);
    assert_eq!(staged.text().unwrap().sources[1].text, "fn staged() {}\n");
    act(Mode, cx);
    act(Tree, cx);
    act(Expand, cx);
    assert!(Arc::ptr_eq(&staged, &doc(cx)));
    cx.update(|_, cx| {
        let r = &v.read(cx).review;
        assert!(r.cache.layout.as_ref().unwrap().split);
        assert_eq!(r.nodes.len(), 3)
    });
    act(Compare(Comparison::Unstaged), cx);
    assert_eq!(doc(cx).text().unwrap().sources[0].text, "fn staged() {}\n");
    act(Find, cx);
    cx.simulate_input("latest");
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(
            v.read(cx).review.cache.layout.as_ref().unwrap().hits.len(),
            1
        )
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| assert!(v.read(cx).review.focus.is_focused(w)));
    cx.simulate_keystrokes("f8");
    cx.run_until_parked();
    assert_eq!(doc(cx).text().unwrap().added, 30000);
    cx.simulate_keystrokes("shift-f8");
    cx.run_until_parked();
    a.write("a.rs", "new");
    cx.dispatch_action(crate::RefreshRepo);
    cx.run_until_parked();
    assert_eq!(doc(cx).text().unwrap().sources[1].text, "new");
    cx.update(|w, cx| {
        v.update(cx, |s, cx| {
            for _ in 0..5 {
                s.review_action(Next, w, cx)
            }
            assert!(s.review.cache.doc.is_none());
            s.open_repository(b.root.clone(), cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(doc(cx).result.request.path, Path::new("only"));
    cx.update(|_, cx| v.update(cx, |s, cx| s.close_repository(cx)));
    cx.run_until_parked();
    assert_eq!(doc(cx).result.request.path, Path::new("dir/b"));
    cx.update(|w, cx| {
        v.update(cx, |s, cx| {
            s.review_action(Prev, w, cx);
            s.close_repository(cx)
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(v.read(cx).review.cache.doc.is_none()));
}

#[gpui::test]
fn review_scale(cx: &mut TestAppContext) {
    use std::time::Instant;
    let a = Fixture::new();
    let profile = std::env::var_os("FLUX_PROFILE").is_some();
    let n = if profile { 5000 } else { 50 };
    for i in 0..n {
        a.write(format!("dir/{i}.txt"), "sample")
    }
    let source = (0..if profile { 30000 } else { 500 })
        .map(|i| format!("item {i}\n"))
        .collect::<String>();
    a.write("a.txt", &source);
    a.commit();
    a.write("a.txt", source.replace("9\n", "8\n"));
    for i in 0..n {
        a.write(format!("dir/{i}.txt"), "changed")
    }
    cx.update(|cx| {
        cx.set_global(Session::default());
        cx.set_global(Theme::new(false));
        cx.set_reduce_motion(true)
    });
    let (v, cx) = cx.add_window_view(Shell::new);
    cx.simulate_resize(size(px(1250.), px(780.)));
    let time = |label: &str, start: Instant| {
        if profile {
            println!("{label} {:?}", start.elapsed())
        }
    };
    let start = Instant::now();
    cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(a.root.clone(), cx)));
    cx.run_until_parked();
    time("open + inline", start);
    let act = |a, cx: &mut VisualTestContext| {
        cx.update(|w, cx| v.update(cx, |s, cx| s.review_action(a, w, cx)));
        cx.run_until_parked()
    };
    let scroll = |cx: &mut VisualTestContext| {
        let start = Instant::now();
        for i in 1..=20 {
            cx.update(|_, cx| {
                v.update(cx, |s, cx| {
                    let r = &s.review;
                    let rows = r.cache.layout.as_ref().unwrap().rows.len();
                    r.tab
                        .scroll
                        .scroll_to_item_strict(i * rows / 21, gpui::ScrollStrategy::Center);
                    cx.notify()
                })
            });
            cx.run_until_parked()
        }
        time("20 jumps", start)
    };
    scroll(cx);
    let start = Instant::now();
    act(Mode, cx);
    time("cached split", start);
    scroll(cx);
    cx.simulate_keystrokes("f7");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let r = &v.read(cx).review;
        assert_eq!(r.hunk, 1);
        assert_eq!(r.files.len(), n + 1)
    });
    let start = Instant::now();
    act(Tree, cx);
    time("tree + redraw", start);
    act(Filter, cx);
    cx.simulate_input("dir/22.txt");
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(v.read(cx).review.files.len(), 1));
    a.git(&["add", "dir/22.txt"]);
    cx.dispatch_action(crate::RefreshRepo);
    cx.run_until_parked();
    act(Compare(Comparison::Staged), cx);
    cx.update(|_, cx| {
        assert_eq!(
            v.read(cx)
                .review
                .cache
                .doc
                .as_ref()
                .unwrap()
                .text()
                .unwrap()
                .sources[1]
                .text,
            "changed"
        )
    });
    a.commit();
    cx.dispatch_action(crate::RefreshRepo);
    cx.run_until_parked();
    cx.update(|_, cx| assert!(v.read(cx).review.cache.doc.is_none()));
}

#[gpui::test]
fn write_workflow(cx: &mut TestAppContext) {
    use super::Write;
    use std::fs;
    let a = Fixture::new();
    let b = Fixture::new();
    a.write("file", "base\n");
    a.commit();
    a.write("file", "next\n");
    a.git(&["config", "user.name", "Local"]);
    a.git(&["config", "user.email", "local@example.invalid"]);
    cx.update(|cx| {
        cx.set_global(Session::default());
        cx.set_global(Theme::new(true));
        cx.set_reduce_motion(true)
    });
    let (v, cx) = cx.add_window_view(Shell::new);
    cx.simulate_resize(size(px(1120.), px(740.)));
    let open = |f: &Fixture, cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked()
    };
    open(&a, cx);
    let act = |op, cx: &mut VisualTestContext| {
        cx.update(|w, cx| v.update(cx, |s, cx| s.review_action(Mutate(op), w, cx)));
        cx.run_until_parked()
    };
    cx.simulate_keystrokes("f6");
    cx.run_until_parked();
    cx.simulate_keystrokes("f12");
    cx.run_until_parked();
    assert_eq!(a.git(&["show", ":file"]), b"base\n");
    act(Write::Confirm, cx);
    assert_eq!(a.git(&["show", ":file"]), b"next\n");
    act(Write::Dismiss, cx);
    cx.simulate_keystrokes("f9");
    cx.run_until_parked();
    cx.simulate_input("Only A");
    cx.run_until_parked();
    let draft = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            v.read(cx)
                .review
                .tab
                .draft
                .as_ref()
                .unwrap()
                .subject
                .read(cx)
                .value()
                .to_owned()
        })
    };
    assert_eq!(draft(cx), "Only A");
    open(&b, cx);
    act(Write::Compose, cx);
    assert!(draft(cx).is_empty());
    open(&a, cx);
    assert_eq!(draft(cx), "Only A");
    let lock = a.root.join(".git/index.lock");
    fs::write(&lock, "foreign").unwrap();
    act(Write::Submit, cx);
    act(Write::Confirm, cx);
    assert_eq!(draft(cx), "Only A");
    fs::remove_file(lock).unwrap();
    act(Write::Dismiss, cx);
    act(Write::Submit, cx);
    act(Write::Confirm, cx);
    assert_eq!(a.git(&["log", "-1", "--format=%s"]), b"Only A\n");
    assert!(draft(cx).is_empty());
}
