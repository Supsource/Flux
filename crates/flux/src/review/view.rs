use super::Action;
use super::*;

pub(super) fn control(
    t: Theme,
    label: impl Into<SharedString>,
    a: Action,
    active: bool,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let label = label.into();
    action(
        t,
        label.clone(),
        cx.listener(move |s, _, w, cx| s.review_action(a, w, cx)),
    )
    .px(XS)
    .gap(XS)
    .typeface(Type::Meta)
    .aria_label(label.clone())
    .aria_selected(active)
    .when(active, |e| e.bg(t.selected).text_color(t.accent))
    .child(label)
}
fn mark(t: Theme, c: Change) -> Div {
    let (s, color) = match c {
        Change::Added => ("A", t.git.added),
        Change::Clean => ("·", t.disabled),
        Change::Modified => ("M", t.git.modified),
        Change::Type => ("T", t.warning),
        Change::Conflict => ("!", t.error),
        Change::Deleted => ("D", t.git.deleted),
        Change::Renamed => ("R", t.git.renamed),
        Change::Copied => ("C", t.git.copied),
        Change::Untracked => ("?", t.git.untracked),
        Change::Ignored => ("I", t.muted),
    };
    div().typeface(Type::Key).text_color(color).child(s)
}
fn path(p: &Path) -> String {
    display(&p.to_string_lossy())
}
impl Shell {
    pub(crate) fn changes_view(&self, t: Theme, status: &Status, cx: &mut Context<Self>) -> Div {
        let r = &self.review;
        let tab = &r.tab;
        let sum = status.summary;
        let weak = cx.weak_entity();
        let count = status.files.as_ref().map_or(0, Vec::len);
        let counts = [
            count,
            sum.staged,
            sum.unstaged,
            sum.untracked,
            sum.conflicts,
            sum.ignored,
        ];
        let nav = column()
            .relative()
            .gap_0()
            .w(px(if tab.browsing { r.width } else { r.nav_size() }))
            .flex_none()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border)
            .track_focus(&r.list)
            .child(
                row()
                    .px(SM)
                    .h(ROW)
                    .gap(XS)
                    .child(div().truncate().typeface(Type::Label).child("Changes"))
                    .child(spacer())
                    .child(
                        control(
                            t,
                            format!("{} {} ⌄", GROUPS[tab.group], counts[tab.group]),
                            Group,
                            tab.group != 0,
                            cx,
                        )
                        .tooltip(tooltip(t, "Filter by change type")),
                    )
                    .child(control(
                        t,
                        if tab.tree { "Flat" } else { "Tree" },
                        Tree,
                        false,
                        cx,
                    )),
            )
            .when(r.groups, |e| {
                e.child(column().gap_0().bg(t.secondary).children(
                    (0..if r.ignored { 6 } else { 5 }).map(|i| {
                        control(
                            t,
                            format!("{}   {}", GROUPS[i], counts[i]),
                            Choose(i),
                            tab.group == i,
                            cx,
                        )
                        .justify_start()
                        .px(MD)
                    }),
                ))
            })
            .child(div().px(SM).py(XS).children(tab.filter.clone()))
            .child(
                row()
                    .px(MD)
                    .h(CONTROL)
                    .typeface(Type::Meta)
                    .text_color(t.muted)
                    .child(format!(
                        "{} file{}",
                        r.files.len(),
                        if r.files.len() == 1 { "" } else { "s" }
                    ))
                    .child(spacer())
                    .child("Index · Disk"),
            )
            .child(divider(t))
            .child(
                uniform_list("changed-files", r.nodes.len(), move |range, _, cx| {
                    let Some(v) = weak.upgrade() else {
                        return vec![];
                    };
                    let s = v.read(cx);
                    let r = &s.review;
                    let Some(files) = s
                        .repo
                        .current
                        .as_ref()
                        .and_then(|(_, snap)| snap.status.as_ref()?.files.as_ref())
                    else {
                        return vec![];
                    };
                    range
                        .filter_map(|i| {
                            let v = v.clone();
                            let indent = |p: &Path| {
                                SM + MD * (p.components().count().saturating_sub(1).min(5) as f32)
                            };
                            let base =
                                |p: &Path| path(Path::new(p.file_name().unwrap_or_default()));
                            Some(match r.nodes.get(i)? {
                                Node::Dir(dir, n) => {
                                    let p = dir.clone();
                                    item(t, ("folder", i), false, move |event, _, cx| {
                                        v.update(cx, |s, cx| {
                                            if event.modifiers().platform
                                                || event.modifiers().control
                                            {
                                                if let Some(files) =
                                                    s.repo.current.as_ref().and_then(|(_, v)| {
                                                        v.status.as_ref()?.files.as_ref()
                                                    })
                                                {
                                                    s.review.tab.marked = s
                                                        .review
                                                        .files
                                                        .iter()
                                                        .filter_map(|&i| files.get(i))
                                                        .filter(|f| f.path.starts_with(&p))
                                                        .map(|f| f.path.clone())
                                                        .collect();
                                                }
                                                cx.notify();
                                                return;
                                            }
                                            if !s.review.tab.closed.remove(&p) {
                                                s.review.tab.closed.insert(p.clone());
                                            }
                                            s.rebuild(cx)
                                        })
                                    })
                                    .w_full()
                                    .pl(indent(dir))
                                    .gap(XS)
                                    .child(
                                        if r.tab.closed.contains(dir) {
                                            Icon::Right
                                        } else {
                                            Icon::Down
                                        }
                                        .draw(t.muted),
                                    )
                                    .child(Icon::Folder.draw(t.muted))
                                    .child(div().truncate().flex_1().child(base(dir)))
                                    .child(
                                        div()
                                            .typeface(Type::Meta)
                                            .text_color(t.muted)
                                            .child(n.to_string()),
                                    )
                                }
                                Node::File(j) => {
                                    let j = *j;
                                    let f = files.get(j)?;
                                    let selected = Some(&f.path) == r.tab.path.as_ref();
                                    let menu_view = v.clone();
                                    item(t, ("change", i), selected, move |event, w, cx| {
                                        v.update(cx, |s, cx| {
                                            let tab = &mut s.review.tab;
                                            if event.modifiers().platform
                                                || event.modifiers().control
                                                || event.modifiers().shift
                                            {
                                                if let Some(p) = s
                                                    .repo
                                                    .current
                                                    .as_ref()
                                                    .and_then(|(_, snap)| {
                                                        snap.status.as_ref()?.files.as_ref()?.get(j)
                                                    })
                                                    .map(|f| f.path.clone())
                                                {
                                                    if tab.marked.is_empty()
                                                        && let Some(old) = &tab.path
                                                    {
                                                        tab.marked.insert(old.clone());
                                                    }
                                                    if !tab.marked.remove(&p) {
                                                        tab.marked.insert(p);
                                                    }
                                                }
                                            } else {
                                                tab.marked.clear()
                                            }
                                            s.review.tab.composing = false;
                                            s.review.tab.browsing = false;
                                            w.focus(&s.review.list, cx);
                                            s.select_file(Some(j), cx)
                                        })
                                    })
                                    .w_full()
                                    .on_mouse_down(MouseButton::Right, move |e, w, cx| {
                                        cx.stop_propagation();
                                        menu_view.update(cx, |s, cx| {
                                            if let Some(p) =
                                                s.repo.current.as_ref().and_then(|(_, snap)| {
                                                    snap.status.as_ref()?.files.as_ref()?.get(j)
                                                })
                                                && !s.review.tab.marked.contains(&p.path)
                                            {
                                                s.review.tab.marked.clear();
                                            }
                                            s.review.tab.composing = false;
                                            s.select_file(Some(j), cx);
                                            s.open(
                                                crate::shell::Overlay::Context(e.position),
                                                w,
                                                cx,
                                            );
                                            s.file_menu = true;
                                        })
                                    })
                                    .when(r.tab.marked.contains(&f.path), |e| {
                                        e.child(Icon::Check.draw(t.accent))
                                    })
                                    .h(if r.tab.tree { CONTROL } else { BAR })
                                    .pl(if r.tab.tree { indent(&f.path) + SM } else { MD })
                                    .gap(XS)
                                    .child(
                                        column()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0()
                                            .child(div().truncate().child(base(&f.path)))
                                            .when(!r.tab.tree, |e| {
                                                e.child(
                                                    div()
                                                        .truncate()
                                                        .typeface(Type::Meta)
                                                        .text_color(t.muted)
                                                        .child(
                                                            f.path
                                                                .parent()
                                                                .filter(|p| {
                                                                    !p.as_os_str().is_empty()
                                                                })
                                                                .map(path)
                                                                .unwrap_or_else(|| "Root".into()),
                                                        ),
                                                )
                                            }),
                                    )
                                    .child(mark(t, f.index))
                                    .child(mark(t, f.worktree))
                                }
                            })
                        })
                        .collect()
                })
                .track_scroll(&tab.nav)
                .flex_1()
                .min_h_0(),
            )
            .child(divider(t))
            .child(row().px(SM).h(ROW).child(control(
                t,
                if r.ignored {
                    "Hide ignored"
                } else {
                    "Show ignored"
                },
                Ignored,
                r.ignored,
                cx,
            )))
            .child(split_handle(t).on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, _| {
                    s.review.drag = Some((e.position.x, s.review.nav_size()))
                }),
            ));
        row()
            .gap_0()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if e.dragging()
                    && let Some((x, start)) = s.review.resizing
                {
                    s.review.ratio = (start + f32::from(e.position.x - x) / s.review.viewport())
                        .clamp(0.32, 0.68);
                    cx.notify()
                }
                if e.dragging()
                    && let Some((x, start)) = s.review.drag
                {
                    s.review.nav_width = (start + f32::from(e.position.x - x)).clamp(160., 400.);
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    s.review.resizing = None;
                    s.review.drag = None;
                    s.review.selecting = false
                }),
            )
            .when(r.nav_size() > 0., |e| e.child(nav))
            .when(!tab.browsing, |el| {
                el.child(if tab.composing {
                    self.composer(t, cx)
                } else if let Some(p) = &tab.path {
                    self.viewer(t, p, cx)
                } else {
                    column().flex_1().items_center().justify_center().child(
                        if r.navigation.is_some() {
                            empty(t, "Reading changes", "Filtering paths…")
                        } else if count == 0 {
                            empty(t, "Working tree clean", "No staged or unstaged changes.")
                        } else {
                            empty(
                                t,
                                "No matching files",
                                "Change your filter or select a file.",
                            )
                        },
                    )
                })
            })
    }
    fn viewer(&self, t: Theme, file: &Path, cx: &mut Context<Self>) -> Div {
        let r = &self.review;
        let tab = &r.tab;
        let cache = &r.cache;
        let p = self.lib.data.review;
        let doc = cache.doc.as_deref();
        let text = doc.and_then(Document::text);
        let narrow = r.nav_size() == 0.;
        let mut main = column()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap_0()
            .track_focus(&r.focus)
            .child(
                row()
                    .flex_none()
                    .px(SM)
                    .h(ROW)
                    .gap(XS)
                    .when(narrow, |e| e.child(control(t, "‹ Files", Files, false, cx)))
                    .child(Icon::File.draw(t.muted))
                    .child(
                        div()
                            .truncate()
                            .flex_1()
                            .typeface(Type::Label)
                            .child(path(file)),
                    )
                    .when_some(text, |e, d| {
                        e.child(
                            div()
                                .text_color(t.git.added)
                                .typeface(Type::Key)
                                .child(format!("+{}", d.added)),
                        )
                        .child(
                            div()
                                .text_color(t.git.deleted)
                                .typeface(Type::Key)
                                .child(format!("−{}", d.removed)),
                        )
                    })
                    .when(r.running.is_some(), |e| {
                        e.child(spinner(t.accent, "diff-load", cx.reduce_motion()))
                    })
                    .when(!r.comparing() && file.to_str().is_some(), |el| {
                        let path = file.to_string_lossy().into_owned();
                        el.child(icon_button(
                            t,
                            Icon::History,
                            "File history",
                            cx.listener(move |s, _, w, cx| s.file_history(path.clone(), w, cx)),
                        ))
                    })
                    .when(r.available(Find), |e| {
                        e.child(icon_button(
                            t,
                            Icon::Search,
                            "Find in diff",
                            cx.listener(|s, _, w, cx| s.review_action(Find, w, cx)),
                        ))
                    })
                    .child(icon_button(
                        t,
                        Icon::Settings,
                        "Diff options",
                        cx.listener(|s, _, w, cx| s.review_action(Options, w, cx)),
                    )),
            )
            .child(
                row()
                    .gap(XS)
                    .px(SM)
                    .flex_none()
                    .flex_wrap()
                    .py(XS)
                    .bg(t.panel)
                    .when(!r.comparing(), |el| {
                        el.children(
                            [
                                (Comparison::Combined, "Combined"),
                                (Comparison::Staged, "Staged"),
                                (Comparison::Unstaged, "Unstaged"),
                            ]
                            .map(|(a, name)| control(t, name, Compare(a), tab.mode == a, cx)),
                        )
                    })
                    .child(spacer())
                    .when(text.is_some(), |e| {
                        e.when(r.viewport() >= SPLIT_MIN, |e| {
                            e.child(control(
                                t,
                                if p.split { "Inline" } else { "Split" },
                                Mode,
                                false,
                                cx,
                            ))
                        })
                        .when(r.available(Forward), |e| {
                            e.child(
                                control(t, "↑", Back, false, cx)
                                    .tooltip(tooltip(t, "Previous hunk")),
                            )
                            .child(
                                control(t, "↓", Forward, false, cx)
                                    .tooltip(tooltip(t, "Next hunk")),
                            )
                        })
                    })
                    .when(r.available(Zoom), |e| {
                        e.child(control(
                            t,
                            ["Fit", "100%", "200%", "400%"][r.zoom],
                            Zoom,
                            false,
                            cx,
                        ))
                    }),
            )
            .child(divider(t));
        if r.options {
            let mut menu = row().flex_wrap().gap(XS).px(SM).py(XS).bg(t.secondary);
            if text.is_some() {
                for (name, a, on) in [
                    ("Ignore spaces", Ignore, p.ignore),
                    ("Show spaces", Space, p.spaces),
                    ("Wrap", Wrap, p.wrap),
                    ("Syntax", Syntax, !p.plain),
                    ("Intraline", Inline, !p.no_inline),
                    ("Expand all", Expand, r.full),
                    ("Collapse", Collapse, false),
                    ("Copy text", Copy, false),
                ] {
                    menu = menu.child(control(t, name, a, on, cx))
                }
                menu = menu
                    .child(control(
                        t,
                        format!("Context {}", p.context()),
                        Lines,
                        false,
                        cx,
                    ))
                    .child(control(t, format!("{} px", p.font()), Font, false, cx));
            }
            for (name, a) in [
                ("Copy hunk", Hunk),
                ("Copy reference", Ref),
                ("Copy path", Relative),
                ("Absolute", Absolute),
                ("Reveal", Reveal),
                ("Edit externally", Edit),
            ] {
                if r.available(a) {
                    menu = menu.child(control(t, name, a, false, cx))
                }
            }
            main = main
                .child(
                    div()
                        .id("review-options")
                        .max_h(px(124.))
                        .overflow_y_scroll()
                        .child(menu),
                )
                .child(divider(t))
        }
        if r.options && doc.is_some_and(|d| !d.regular && d.text().is_some()) {
            main = main.child(
                div()
                    .px(MD)
                    .typeface(Type::Meta)
                    .child("External actions require a regular working file."),
            )
        }
        if let Some(error) = cache.error {
            return main.child(message(Icon::Error, t.error, error).p(MD));
        }
        let Some(doc) = doc else {
            return main.child(div().p(MD).text_color(t.muted).child("Loading comparison…"));
        };
        let [a, b] = &doc.result.files;
        let [index, work] = doc.result.changes;
        let mut info = vec![format!("{:?} → {:?}", a.endpoint, b.endpoint)];
        if r.comparing() {
            info.push(format!("{index:?}"))
        } else if index != Change::Clean {
            info.push(format!("Index {index:?}"))
        }
        if work != Change::Clean {
            info.push(format!("Disk {work:?}"))
        }
        if a.mode != b.mode || a.mode == Some(0o120000) {
            info.push(format!("{} → {}", mode(a), mode(b)))
        }
        if let Some(txt) = text {
            if txt.sources.iter().any(|s| s.lfs) {
                info.push("LFS pointer".into())
            }
            if p.ignore {
                info.insert(0, "Ignoring whitespace".into())
            }
            if txt.added + txt.removed == 0 {
                info.insert(0, "No line changes".into())
            }
        }
        main = main.child(
            row()
                .px(MD)
                .flex_none()
                .h(CONTROL)
                .typeface(Type::Meta)
                .text_color(if p.ignore && text.is_some() {
                    t.warning
                } else {
                    t.muted
                })
                .child(div().truncate().flex_1().child(info.join("   ·   ")))
                .when_some(
                    cache.layout.as_ref().filter(|l| !l.hunks.is_empty()),
                    |e, l| {
                        e.child(format!(
                            "{}/{} hunk{}",
                            r.hunk + 1,
                            l.hunks.len(),
                            if l.hunks.len() == 1 { "" } else { "s" }
                        ))
                    },
                ),
        );
        if a.path != b.path {
            main = main.child(
                div()
                    .px(MD)
                    .typeface(Type::Meta)
                    .truncate()
                    .child(format!("From {}", path(&a.path))),
            )
        }
        if tab.search && text.is_some() {
            let n = cache.layout.as_ref().map_or(0, |l| l.hits.len());
            main = main.child(
                row()
                    .px(SM)
                    .gap(XS)
                    .py(XS)
                    .flex_none()
                    .child(div().flex_1().min_w_0().children(tab.find.clone()))
                    .child(control(t, "Aa", Case, tab.exact, cx))
                    .child(div().typeface(Type::Meta).child(format!(
                        "{}/{}{}",
                        (r.hit + 1).min(n),
                        n,
                        if n >= 10000 { "+" } else { "" }
                    )))
                    .child(control(t, "‹", Match(true), false, cx))
                    .child(control(t, "›", Match(false), false, cx))
                    .child(control(t, "×", Find, false, cx)),
            )
        }
        if let (Some(txt), Some(l)) = (text, &cache.layout) {
            if l.truncated {
                main = main.child("Display limit reached · remaining rows omitted")
            }
            if l.rows.is_empty() {
                return main.child(div().p(MD).child("No text in this comparison"));
            }
            main.child(self.code(t, cx)).child(divider(t)).child(
                row()
                    .px(MD)
                    .h(LINE)
                    .typeface(Type::Meta)
                    .text_color(t.muted)
                    .child(if l.split { "Side by side" } else { "Inline" })
                    .child(spacer())
                    .child(format!(
                        "UTF-8   ·   {} → {}",
                        txt.sources[0].ending(),
                        txt.sources[1].ending()
                    )),
            )
        } else {
            main.child(special(t, doc, r.zoom))
        }
    }
}
fn mode(m: &diff::Metadata) -> String {
    m.mode.map_or_else(|| "Absent".into(), |v| format!("{v:o}"))
}
fn special(t: Theme, d: &Document, zoom: usize) -> Div {
    let heading = match &d.result.body {
        Body::Images(_) => "Image comparison",
        Body::Binary => "Binary file",
        Body::UnsupportedEncoding => "Unsupported encoding · expected UTF-8",
        Body::Conflict => "Unmerged · open Resolve conflicts to inspect stages",
        Body::Submodule => "Submodule",
        Body::Limited(diff::Limit::Image) => "Invalid image or image limit exceeded",
        Body::Limited(diff::Limit::Bytes) => "Preview exceeds 4 MiB",
        Body::Limited(diff::Limit::Lines) => "Preview exceeds 80,000 lines",
        Body::Limited(diff::Limit::LongLine) => "Line exceeds 16 KiB",
        Body::Unavailable => "Git object unavailable locally",
        _ => "Preparing…",
    };
    let mut el = column()
        .flex_1()
        .min_h_0()
        .p(MD)
        .child(div().typeface(Type::Heading).child(heading));
    if let (Some(a), Some(b)) = (d.result.files[0].size, d.result.files[1].size) {
        el = el.child(
            div()
                .text_color(t.muted)
                .child(format!("{:+} bytes", b as i64 - a as i64)),
        )
    }
    if matches!(d.result.body, Body::Conflict) {
        return el;
    }
    if !d.regular {
        el = el.child("External actions require a regular working file.")
    }
    el.child(row().flex_1().min_h_0().items_stretch().children(
        d.result.files.iter().enumerate().map(|(i, m)| {
            let mut side = column()
                .flex_1()
                .min_w_0()
                .child(format!("{:?}   ·   {}", m.endpoint, mode(m)))
                .when_some(m.size, |e, n| e.child(format!("{n} bytes")))
                .when(m.id.is_none(), |e| {
                    e.child(
                        div()
                            .typeface(Type::Key)
                            .text_color(t.muted)
                            .child("No object ID"),
                    )
                })
                .when_some(m.id.as_ref(), |e, id| {
                    e.child(
                        div()
                            .truncate()
                            .typeface(Type::Key)
                            .text_color(t.muted)
                            .child(id.0.clone()),
                    )
                });
            if let Some(im) = &d.images[i] {
                let size = im.size(0);
                let (w, h) = (i32::from(size.width), i32::from(size.height));
                let scale = [1., 1., 2., 4.][zoom];
                side = side.child(format!("{w} × {h}")).child(
                    div()
                        .id(("preview", i))
                        .flex_1()
                        .min_h_0()
                        .bg(t.secondary)
                        .overflow_scroll()
                        .child(img(im.clone()).object_fit(ObjectFit::Contain).when_else(
                            zoom == 0,
                            |e| e.size_full(),
                            |e| e.w(px(w as f32 * scale)).h(px(h as f32 * scale)),
                        )),
                );
            }
            side
        }),
    ))
}
impl Shell {
    pub(crate) fn show_delta(
        &mut self,
        v: Arc<flux_git::branches::FileComparison>,
        i: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(delta) = v.files.get(i) else { return };
        let r = &mut self.review;
        if let Some(c) = r.navigation.take() {
            c.cancel()
        }
        r.clear(cx);
        r.cancel_preview();
        r.tab.path = Some(delta.path.clone());
        r.tab.mode = Comparison::Combined;
        r.tab.browsing = false;
        r.tab.scroll = Default::default();
        r.gaps.clear();
        r.full = false;
        r.options = false;
        r.comparison = Some((v, i));
        self.schedule(cx)
    }
    pub(crate) fn comparison_view(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let r = &self.review;
        let Some((v, i)) = &r.comparison else {
            return column();
        };
        let list = v.clone();
        let weak = cx.weak_entity();
        let selected = *i;
        let nav = uniform_list("delta-list", list.files.len(), move |range, _, _| {
            range
                .map(|j| {
                    let v = list.clone();
                    let f = &list.files[j];
                    let weak = weak.clone();
                    item(t, ("delta", j), selected == j, move |_, _, cx| {
                        let _ = weak.update(cx, |s, cx| s.show_delta(v.clone(), j, cx));
                    })
                    .w_full()
                    .child(div().truncate().child(format!(
                        "{:?}  {}",
                        f.change,
                        path(&f.path)
                    )))
                })
                .collect()
        })
        .flex_1()
        .min_h_0();
        let label = format!(
            "{} → {}  ·  {} files",
            if v.relative {
                "Merge base".into()
            } else {
                revision_label(&v.from)
            },
            revision_label(&v.to),
            v.files.len()
        );
        column()
            .flex_1()
            .min_h_0()
            .child(
                row()
                    .px(SM)
                    .h(ROW)
                    .flex_none()
                    .child(badge(t, "Read only"))
                    .child(div().flex_1().truncate().child(label))
                    .child(
                        action(t, "end-delta", cx.listener(|s, _, _, cx| s.exit_delta(cx))).child(
                            if self.history.active {
                                "History"
                            } else {
                                "Working changes"
                            },
                        ),
                    ),
            )
            .child(divider(t))
            .child(
                row()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .when(r.nav_size() > 0., |el| {
                        el.child(column().w(px(r.nav_size())).bg(t.panel).child(nav))
                    })
                    .when(!r.tab.browsing, |el| {
                        el.child(self.viewer(t, &v.files[*i].path, cx))
                    }),
            )
    }
}

fn revision_label(v: &str) -> String {
    if v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit()) {
        v[..10].to_owned()
    } else {
        display(v)
    }
}
