//! History investigation uses the shared cancellable History job and checkout writer gate.
use super::*;
use crate::history::resolve::highlight_line;
use flux_git::{
    Repository,
    history::bisect::{Decision, Session, Verdict},
    mutation::Failure,
};

pub(super) struct Lab {
    external: Option<bisect::External>,
    cache: BlameCache,
    catalog: Option<Arc<Catalog>>,
    bisect: bool,
    tip: String,
    path: Entity<Input>,
    term: Entity<Input>,
    selected: usize,
    scroll: UniformListScrollHandle,
    options: Options,
    compact: bool,
    working: bool,
    source: Option<Arc<Blame>>,
    trail: Option<Arc<Lineage>>,
    session: Option<(Arc<Catalog>, Arc<Session>)>,
    confirm: Option<Decision>,
}
#[derive(Clone, Copy)]
enum Tool {
    Blame,
    Working,
    Follow,
    Exact,
    Folder,
    Counts,
    Changed,
    Trace,
    Find,
    Origin,
    Inspect,
    Space,
    Moves,
    Copies,
    Compact,
    Preview,
    Prior,
    Decide(Decision),
}
fn storage(cat: &Catalog) -> Result<PathBuf, Issue> {
    if cfg!(test) {
        return Ok(cat
            .snapshot()
            .location
            .root
            .parent()
            .ok_or(Failure::Recovery)?
            .join("test-bisect"));
    }
    Ok(flux_core::Storage::discover()
        .map_err(|_| Failure::Recovery)?
        .recovery_dir()
        .with_file_name("bisect-v1"))
}
fn field(label: &'static str, value: &str, cx: &mut Context<Shell>) -> Entity<Input> {
    cx.new(|cx| {
        let mut v = Input::new(Field::Single, label, cx);
        v.initialize(value);
        v
    })
}
impl Shell {
    fn lab(&mut self) -> Option<&mut Lab> {
        self.history.desk.as_mut()?.lab.as_mut()
    }
    pub(in crate::history) fn investigate(
        &mut self,
        bisect: bool,
        path: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        let h = &mut self.history;
        let Some(sel) = &h.selection else { return };
        let tip = sel.id.clone();
        let (first, second) = if bisect {
            if let Some(pin) = &h.pin {
                (pin.clone(), tip.clone())
            } else {
                (
                    tip.clone(),
                    snap.metadata
                        .head
                        .commit()
                        .map(|v| v.id.0.clone())
                        .unwrap_or_default(),
                )
            }
        } else {
            (
                path.or_else(|| (!h.query.path.is_empty()).then(|| h.query.path.clone()))
                    .or_else(|| {
                        sel.files
                            .as_ref()
                            .ok()?
                            .files
                            .first()?
                            .path
                            .to_str()
                            .map(String::from)
                    })
                    .unwrap_or_default(),
                String::new(),
            )
        };
        let mut d = Desk::new(
            if bisect {
                Action::Bisect
            } else {
                Action::Investigate
            },
            cx,
        );
        d.lab = Some(Lab {
            external: None,
            cache: Default::default(),
            catalog: h.walk.as_ref().map(|v| v.catalog.clone()),
            tip,
            bisect,
            path: field(
                if bisect {
                    "Known good ID or full ref"
                } else {
                    "Repository-relative path"
                },
                &first,
                cx,
            ),
            term: field(
                if bisect {
                    "Known bad ID or full ref"
                } else {
                    "Text to find or trace"
                },
                &second,
                cx,
            ),
            selected: 0,
            scroll: Default::default(),
            options: Default::default(),
            compact: false,
            working: false,
            source: None,
            trail: None,
            session: None,
            confirm: None,
        });
        if bisect && let Some(l) = &d.lab {
            for input in [&l.path, &l.term] {
                cx.subscribe(input, |s, _, _: &Edited, cx| {
                    if let Some(l) = s.lab()
                        && l.bisect
                        && l.session.as_ref().is_none_or(|(_, v)| !v.active)
                    {
                        l.confirm = None;
                        l.session = None;
                        s.history.interrupt();
                        s.history.error = None;
                        cx.notify();
                    }
                })
                .detach();
            }
        }
        h.reset(cx);
        h.desk = Some(d);
        w.focus(&h.focus, cx);
        self.analyze(if bisect { Tool::Preview } else { Tool::Blame }, w, cx)
    }
    fn lab_graph(&mut self, q: Query, cx: &mut Context<Self>) {
        self.history.desk = None;
        self.navigate(q, cx)
    }
    fn analyze(&mut self, tool: Tool, w: &mut Window, cx: &mut Context<Self>) {
        use Tool::*;
        if self.history.busy || self.branches.writing {
            return;
        }
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        w.focus(&self.history.focus, cx);
        cx.notify();
        let Some(l) = self.lab() else { return };
        let mut path = l.path.read(cx).value().to_owned();
        let term = l.term.read(cx).value().to_owned();
        let mut tip = l.tip.clone();
        let i = l.selected;
        if !matches!(tool, Decide(_)) {
            l.confirm = None
        }
        match tool {
            Preview => {
                l.session = None;
                self.history_job(
                    cx,
                    move |c| {
                        let a = Arc::new(Catalog::inspect(snap, &c)?);
                        if let Some(ext) = a.external_bisect(&c)? {
                            return Ok((None, Some(ext)));
                        }
                        let session = match a.bisect_resume(&storage(&a)?, &c)? {
                            Some(v) => v,
                            None => a.bisect_plan(path.trim(), term.trim(), &c)?,
                        };
                        Ok((Some((a, Arc::new(session))), None))
                    },
                    |s, p, _| {
                        if let Some(l) = s.lab() {
                            (l.session, l.external) = p;
                        }
                    },
                );
                return;
            }
            Decide(d) => {
                let Some((_, session)) = &l.session else {
                    return;
                };
                if session.active == matches!(d, Decision::Start)
                    || session.candidate.is_none()
                        && matches!(d, Decision::Checkout | Decision::Mark(_))
                {
                    return;
                }
                if let Decision::Mark(_) = d
                    && session.detached().is_some_and(|id| id != session.focus())
                {
                    self.history.error =
                        Some("Check out the next candidate before classification.");
                    return;
                }
                if l.confirm != Some(d) {
                    l.confirm = Some(d);
                    return;
                }
                l.confirm = None;
                let Some((a, s)) = l.session.clone() else {
                    return;
                };
                self.decide(a, s, d, cx);
                return;
            }
            Inspect => {
                let key = if let Some((_, s)) = &l.session {
                    Some(s.focus().to_owned())
                } else if let Some(v) = &l.trail {
                    v.rows.get(i).map(|r| r.id.clone())
                } else {
                    l.source
                        .as_ref()
                        .and_then(|b| b.lines.get(i)?.commit.clone())
                };
                if let Some(id) = key {
                    if l.bisect {
                        self.history.bisect_focus = Some(id.clone())
                    }
                    self.lab_graph(
                        Query {
                            scope: Scope::Tip(id),
                            ..Default::default()
                        },
                        cx,
                    )
                }
                return;
            }
            Find => {
                let Some(source) = l.source.clone() else {
                    return;
                };
                if term.is_empty() {
                    return;
                }
                self.history_job(
                    cx,
                    move |c| {
                        let n = source.lines.len();
                        for index in 1..=n {
                            c.check()?;
                            let j = (index + i) % n;
                            if source.source[source.lines[j].range.clone()].contains(&term) {
                                return Ok(Some(j));
                            }
                        }
                        Ok(None)
                    },
                    |s, result, _| {
                        if let Some(j) = result {
                            if let Some(l) = s.lab() {
                                l.selected = j;
                                l.scroll.scroll_to_item(j, ScrollStrategy::Top)
                            }
                        } else {
                            s.history.error = Some("No source match")
                        }
                    },
                );
                return;
            }
            Compact => {
                l.compact = !l.compact;
                return;
            }
            Exact | Folder | Trace | Counts | Changed => {
                let mut query = Query {
                    scope: Scope::Tip(tip),
                    path,
                    ..Default::default()
                };
                match tool {
                    Folder => {
                        query.path = std::path::Path::new(&query.path)
                            .parent()
                            .and_then(|p| p.to_str())
                            .unwrap_or("")
                            .into()
                    }
                    Trace => {
                        let Some(b) = &l.source else { return };
                        if b.working || b.lines.is_empty() {
                            return;
                        }
                        query.path = b.path.clone();
                        query.scope = Scope::Tip(b.id.clone());
                        query.content = Some(Content::Lines(i as u32 + 1, i as u32 + 1))
                    }
                    Counts | Changed => {
                        query.content = Some(if matches!(tool, Counts) {
                            Content::Occurrences(term)
                        } else {
                            Content::ChangedLines(term)
                        });
                        query.case_sensitive = true
                    }
                    _ => {}
                }
                self.lab_graph(query, cx);
                return;
            }
            Follow => {
                self.history_job(
                    cx,
                    move |c| Catalog::inspect(snap, &c)?.lineage(&tip, &path, &c),
                    |s, v, _| {
                        if let Some(l) = s.lab() {
                            l.source = None;
                            l.trail = Some(Arc::new(v));
                            l.selected = 0;
                            l.scroll = Default::default()
                        }
                    },
                );
                return;
            }
            Space => l.options.whitespace = !l.options.whitespace,
            Moves => l.options.moves = !l.options.moves,
            Copies => l.options.copies = !l.options.copies,
            Working => l.working = true,
            Blame | Origin | Prior => l.working = false,
        }
        let mut original = 0;
        if matches!(tool, Prior) {
            let Some((id, file)) = l
                .source
                .as_ref()
                .and_then(|v| v.lines.get(i)?.previous.clone())
            else {
                return;
            };
            path = file;
            tip = id;
        }
        if matches!(tool, Origin) {
            if let Some(v) = &l.trail {
                let Some(r) = v.rows.get(i) else { return };
                tip = r.id.clone();
                path = r.path.clone()
            } else {
                let Some(a) = l.source.as_ref().and_then(|v| v.lines.get(i)) else {
                    return;
                };
                let Some(id) = a.commit.clone() else { return };
                tip = id;
                path = a.path.clone();
                original = a.original.saturating_sub(1)
            }
        }
        let working = l.working;
        let opts = l.options;
        let mut cache = std::mem::take(&mut l.cache);
        let existing = l.catalog.clone().filter(|a| a.matches(&snap));

        l.source = None;
        l.trail = None;
        self.history_job(
            cx,
            move |c| {
                let cat = match existing {
                    Some(v) => v,
                    None => Arc::new(Catalog::inspect(snap, &c)?),
                };
                let data = if working {
                    Arc::new(cat.blame(&cat.jump("HEAD", &c)?, &path, true, opts, &c)?)
                } else {
                    cache.get(cat.clone(), &tip, &path, opts, &c)?
                };
                Ok((cat, cache, data))
            },
            move |s, (cat, cache, data), cx| {
                if s.repo.current.as_ref().is_none_or(|(_, snap)| {
                    snap.location != cat.snapshot().location || working && !cat.matches(snap)
                }) {
                    s.history.error = Some("Working snapshot changed. Reload attribution.");
                    return;
                }
                if let Some(l) = s.lab() {
                    l.catalog = Some(cat);
                    l.cache = cache;
                    if !working {
                        l.tip = data.id.clone()
                    }
                    l.path = field("Repository-relative path", &data.path, cx);
                    l.selected = original.min(data.lines.len().saturating_sub(1));
                    l.scroll = Default::default();
                    l.scroll.scroll_to_item(l.selected, ScrollStrategy::Top);
                    l.source = Some(data)
                }
            },
        )
    }
    fn decide(&mut self, a: Arc<Catalog>, s: Arc<Session>, d: Decision, cx: &mut Context<Self>) {
        let dir = a.snapshot().location.git_dir.clone();
        if self.sync.busy()
            || self.review.writing()
            || self.review.comparing()
            || self
                .repo
                .current
                .as_ref()
                .is_none_or(|(_, v)| v.location.git_dir != dir)
        {
            return;
        }
        let c = Cancel::default();
        self.branches.writing = true;
        self.branches.stop = Some((dir.clone(), c.clone()));
        self.history.interrupt();
        self.history.busy = true;
        self.history.error = None;
        let generation = self.history.generation;
        let job = cx.background_spawn(async move {
            let root = storage(&a)?;
            a.bisect_decide(&root, &s, d, &c)?;
            if d == Decision::End {
                return Ok(None);
            }
            let verify = Cancel::default();
            let snap = Repository::open(&a.snapshot().location.root, &verify)?.snapshot(
                0,
                Default::default(),
                &verify,
            )?;
            let next = Arc::new(Catalog::inspect(snap.into(), &verify)?);
            let session = next
                .bisect_resume(&root, &verify)?
                .ok_or(Issue::Uncertain)?;
            Ok::<_, Issue>(Some((next, Arc::new(session))))
        });
        cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |s, cx| {
                s.branches.writing = false;
                s.branches.stop = None;
                if s.repo
                    .current
                    .as_ref()
                    .is_some_and(|(_, v)| v.location.git_dir == dir)
                {
                    if generation == s.history.generation {
                        s.history.busy = false;
                        match result {
                            Ok(Some(p)) => {
                                if let Some(l) = s.lab() {
                                    l.session = Some(p)
                                }
                            }
                            Ok(None) => {
                                s.history.leave(cx);
                                s.lib.message = Some("Bisect ended".into())
                            }
                            Err(e) => s.history.error = Some(e.message()),
                        }
                    }
                    s.refresh(Refresh::Full, cx)
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn lab_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.history.focus.is_focused(w) {
            if key == "escape" {
                w.focus(&self.history.focus, cx);
                return true;
            }
            return false;
        }
        let Some(l) = self.lab() else { return false };
        if key == "escape" {
            if l.confirm.take().is_none() {
                self.toggle_history(w, cx)
            }
            cx.notify();
            return true;
        }
        if self.history.busy {
            return false;
        }
        let Some(l) = self.lab() else { return false };
        use Tool::*;
        if l.confirm.is_some() && key != "enter" {
            return true;
        }
        let tool = match key {
            "/" => {
                w.focus(&l.term.focus_handle(cx), cx);
                return true;
            }
            "enter" if l.confirm.is_some() => Decide(l.confirm.unwrap_or(Decision::Start)),
            "enter" => Inspect,
            "s" if l.bisect => Decide(Decision::Start),
            "g" if l.bisect => Decide(Decision::Mark(Verdict::Good)),
            "b" if l.bisect => Decide(Decision::Mark(Verdict::Bad)),
            "k" if l.bisect => Decide(Decision::Mark(Verdict::Skip)),
            "c" if l.bisect => Decide(Decision::Checkout),
            "x" if l.bisect => Decide(Decision::End),
            _ if l.bisect => return false,
            "w" => Working,
            "h" => Blame,
            "f" => Follow,
            "o" => Origin,
            "p" => Prior,
            "l" => Trace,
            "n" => Find,
            "up" | "down" => {
                let count = l.source.as_ref().map_or_else(
                    || l.trail.as_ref().map_or(0, |v| v.rows.len()),
                    |b| b.lines.len(),
                );
                l.selected = if key == "up" {
                    l.selected.saturating_sub(1)
                } else {
                    (l.selected + 1).min(count.saturating_sub(1))
                };
                l.scroll.scroll_to_item(l.selected, ScrollStrategy::Top);
                cx.notify();
                return true;
            }
            _ => return false,
        };
        self.analyze(tool, w, cx);
        true
    }
    pub(super) fn lab_view(&self, l: &Lab, t: Theme, cx: &mut Context<Self>) -> Div {
        use Tool::*;
        let btn = |name, tool| control(t, name, cx, move |s, w, cx| s.analyze(tool, w, cx));
        let mut pane = column()
            .min_h_0()
            .flex_1()
            .gap_0()
            .child(
                row()
                    .min_h(BAR)
                    .px(SM)
                    .child(control(t, "← History", cx, |s, w, cx| {
                        s.toggle_history(w, cx)
                    }))
                    .child(if l.bisect {
                        "Bisect"
                    } else {
                        "File investigation"
                    })
                    .child(spacer())
                    .child(meta(
                        t,
                        if l.bisect {
                            "Manual classification".to_owned()
                        } else {
                            format!("Selected commit   {}", &l.tip[..10])
                        },
                    )),
            )
            .child(divider(t));
        if self.history.busy {
            return pane.child(
                row()
                    .p(MD)
                    .child("Checking repository…")
                    .when(!self.branches.writing, |r| {
                        r.child(control(t, "Cancel", cx, |s, _, _| s.history.job.cancel()))
                    }),
            );
        }
        if let Some(e) = self.history.error {
            pane = pane.child(meta(t, e).p(SM).text_color(t.warning))
        }
        if let Some(ext) = &l.external {
            let mut panel = column()
                .p(MD)
                .child("External Git bisect · inspection only")
                .child(meta(t, format!("HEAD   {}", ext.head)));
            if let Some(id) = &ext.no_checkout {
                panel = panel.child(meta(t, format!("BISECT_HEAD   {id}")))
            }
            for (name, id) in &ext.boundaries {
                panel = panel.child(meta(t, format!("{}   {id}", display(name))))
            }
            return pane.child(panel.id("external-bisect").overflow_y_scroll());
        }
        if l.bisect {
            let mut body = column().p(MD);
            if l.session.as_ref().is_none_or(|(_, s)| !s.active) {
                body=body.child(row().child(meta(t,"Good")).child(div().flex_1().child(l.path.clone()))).child(row().child(meta(t,"Bad")).child(div().flex_1().child(l.term.clone())).child(btn("Check boundaries",Preview))).child(meta(t,"Use IDs or full refs. Select a known good ancestor in History to test against HEAD."))
            }
            if let Some((a, s)) = &l.session {
                let (good, bad) = s.boundaries();
                let status = if a
                    .snapshot()
                    .status
                    .as_ref()
                    .is_some_and(|v| v.summary.clean())
                {
                    "Clean snapshot"
                } else {
                    "Review changes"
                };
                body = body
                    .child(divider(t))
                    .child(meta(
                        t,
                        format!(
                            "Original   {}   ·   {}   ·   {status}",
                            display(s.branch()),
                            &s.original()[..10]
                        ),
                    ))
                    .child(
                        meta(t, format!("Good   {}   {}", good, display(&s.good_subject)))
                            .text_color(t.git.added),
                    )
                    .child(
                        meta(t, format!("Bad      {}   {}", bad, display(&s.bad_subject)))
                            .text_color(t.git.deleted),
                    )
                    .child(divider(t));
                let ambiguous = s.candidate.is_none() && s.remaining.len() > 1;
                let title = if !s.active {
                    "Ancestry verified"
                } else if s.candidate.is_some() {
                    "Test candidate"
                } else if ambiguous {
                    "Ambiguous · skipped candidates remain"
                } else {
                    "First bad commit"
                };
                body = body
                    .child(row().child(title).child(spacer()).child(meta(
                        t,
                        format!(
                            "{} possible   ·   {} decisions",
                            s.remaining.len(),
                            s.marks().len()
                        ),
                    )))
                    .child(format!("{}   {}", s.focus(), display(&s.subject)))
                    .child(meta(
                        t,
                        match s.detached() {
                            Some(id) if id == s.focus() => {
                                "Candidate checked out · detached HEAD".into()
                            }
                            Some(id) => format!("Inspecting only · checkout remains at {id}"),
                            None => "Inspection only · no checkout".into(),
                        },
                    ));
                if ambiguous {
                    for id in &s.remaining {
                        body = body.child(meta(t, id.clone()))
                    }
                }
                if let Some(d) = l.confirm {
                    let note = match d {
                        Decision::Start => "Save this investigation locally? Files stay in place.",
                        Decision::Checkout => {
                            "Detach HEAD and update files to this candidate? A recovery ref will retain the original tip."
                        }
                        Decision::End => {
                            "End this investigation? Restore the original branch if detached. Dirty files block restoration."
                        }
                        Decision::Mark(Verdict::Good) => {
                            "Mark this candidate good? Only confirm after verifying the problem is absent."
                        }
                        Decision::Mark(Verdict::Bad) => {
                            "Mark this candidate bad? Only confirm after reproducing the problem."
                        }
                        Decision::Mark(Verdict::Skip) => {
                            "Skip this candidate as untestable? The result may be ambiguous."
                        }
                    };
                    body = body.child(meta(t, note).text_color(t.warning)).child(
                        row()
                            .child(control(t, "Cancel", cx, |s, _, _| {
                                if let Some(l) = s.lab() {
                                    l.confirm = None
                                }
                            }))
                            .child(btn("Confirm", Decide(d)).text_color(t.accent)),
                    )
                } else {
                    let mut actions = row().flex_wrap().child(btn("Show in graph", Inspect));
                    if !s.active {
                        actions = actions.child(
                            btn("Start bisect", Decide(Decision::Start)).text_color(t.accent),
                        )
                    } else {
                        if s.candidate.is_some() {
                            if s.detached() != Some(s.focus()) {
                                actions =
                                    actions.child(btn("Check out…", Decide(Decision::Checkout)))
                            }
                            for (name, v) in [
                                ("Good", Verdict::Good),
                                ("Bad", Verdict::Bad),
                                ("Skip", Verdict::Skip),
                            ] {
                                if s.detached().is_none_or(|id| id == s.focus()) {
                                    actions = actions.child(btn(name, Decide(Decision::Mark(v))))
                                }
                            }
                        }
                        actions = actions
                            .child(btn("End bisect…", Decide(Decision::End)).text_color(t.warning))
                    }
                    body = body.child(actions).child(meta(
                        t,
                        "No commands run automatically. Test manually. Return with G from History.",
                    ))
                }
                for (id, v) in s.marks().iter().rev() {
                    body = body.child(meta(t, format!("{v:?}   {id}")))
                }
            }
            return pane.child(body.flex_1().min_h_0().id("bisect").overflow_y_scroll());
        }
        pane = pane
            .child(
                row()
                    .p(SM)
                    .child(div().flex_1().min_w_0().child(l.path.clone()))
                    .child(btn("Blame", Blame))
                    .child(btn("Working", Working))
                    .child(btn("Follow", Follow))
                    .child(btn("Exact", Exact))
                    .child(btn("Folder", Folder)),
            )
            .child(
                row()
                    .px(SM)
                    .child(div().min_w_0().flex_1().child(l.term.clone()))
                    .child(btn("Find next", Find))
                    .child(btn("Count changed", Counts))
                    .child(btn("Changed line", Changed)),
            )
            .child(divider(t));
        let weak = cx.weak_entity();
        let selected = l.selected;
        let pick = move |i: usize| {
            let weak = weak.clone();
            move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |s, cx| {
                    w.focus(&s.history.focus, cx);
                    if let Some(l) = s.lab() {
                        l.selected = i
                    }
                    cx.notify()
                });
            }
        };
        if let Some(v) = &l.trail {
            let v = v.clone();
            let data = v.clone();
            let list = uniform_list("lineage", v.rows.len(), move |range, _, _| {
                range
                    .map(|i| {
                        let r = &data.rows[i];
                        let name = if let Some(old) = &r.previous {
                            format!("{} → {}", display(old), display(&r.path))
                        } else {
                            display(&r.path)
                        };
                        item(t, ("revision", i), i == selected, pick(i))
                            .h(ROW)
                            .w_full()
                            .child(meta(t, r.change.clone()).text_color(t.accent))
                            .child(meta(t, r.id[..10].to_owned()))
                            .child(meta(t, name))
                            .child(div().flex_1().truncate().child(display(&r.subject)))
                            .child(meta(t, display(&r.author)))
                            .child(meta(t, r.date.chars().take(10).collect::<String>()))
                    })
                    .collect::<Vec<_>>()
            })
            .track_scroll(&l.scroll)
            .min_h_0()
            .flex_1();
            return pane
                .child(
                    row()
                        .px(SM)
                        .child(meta(
                            t,
                            if v.truncated {
                                "Partial · heuristic rename history"
                            } else {
                                "Rename history · similarity is heuristic"
                            },
                        ))
                        .child(spacer())
                        .child(btn("Open revision", Origin))
                        .child(btn("Inspect commit", Inspect)),
                )
                .child(list);
        }
        let opts = l.options;

        let toggle =
            |name, tool, on| btn(name, tool).when(on, |d| d.bg(t.secondary).text_color(t.accent));
        pane = pane.child(
            row()
                .px(SM)
                .flex_wrap()
                .child(meta(
                    t,
                    if l.working {
                        "Working snapshot"
                    } else {
                        "Committed"
                    },
                ))
                .child(toggle("Ignore spaces", Space, opts.whitespace))
                .child(toggle("Moves", Moves, opts.moves))
                .child(toggle("Copies", Copies, opts.copies))
                .child(toggle("Compact", Compact, l.compact)),
        );
        let Some(b) = &l.source else { return pane };
        let data = b.clone();
        let compact = l.compact;
        let list = uniform_list("attribution", b.lines.len(), move |range, _, _| {
            range
                .map(|i| {
                    let a = &data.lines[i];
                    let first = i == 0 || data.lines[i - 1].commit != a.commit || i == selected;
                    let author = if first {
                        a.commit.as_ref().map_or_else(
                            || "Uncommitted".to_owned(),
                            |id| format!("{}   {}", &id[..8], display(&a.author)),
                        )
                    } else {
                        String::new()
                    };
                    let line =
                        highlight_line(t, &data.source[a.range.clone()], &a.range, &data.spans);
                    item(t, ("blame", i), i == selected, pick(i))
                        .h(LINE + XS)
                        .w_full()
                        .gap(SM)
                        .px(SM)
                        .when(!compact, |v| {
                            v.child(
                                meta(t, author)
                                    .w(QUICK - LINE * 3.)
                                    .truncate()
                                    .when(first, |v| v.text_color(t.accent)),
                            )
                        })
                        .child(meta(t, format!("{:>5}", i + 1)).w(LINE * 2.5))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .typeface(Type::Key)
                                .whitespace_nowrap()
                                .child(line),
                        )
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&l.scroll)
        .min_h_0()
        .flex_1();
        pane = pane.child(divider(t)).child(list).child(divider(t));
        if let Some(a) = b.lines.get(selected) {
            let age = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64)
                .saturating_sub(a.time)
                / 86400;
            let label = if a.commit.is_some() {
                format!(
                    "{}   ·   {}d ago   ·   {}",
                    display(&a.author),
                    age.max(0),
                    display(&a.subject)
                )
            } else {
                "Uncommitted working text".into()
            };
            pane = pane
                .child(
                    row()
                        .px(SM)
                        .child(div().min_w_0().flex_1().truncate().child(label))
                        .when(a.commit.is_some(), |v| {
                            v.when(a.previous.is_some(), |el| {
                                el.child(btn("Prior file", Prior))
                            })
                            .child(btn("Open origin", Origin))
                            .child(btn("Inspect commit", Inspect))
                        })
                        .when(!b.working, |v| v.child(btn("Trace line", Trace))),
                )
                .child(
                    meta(
                        t,
                        format!(
                            "{}:{}   ·   {} lines   ·   {}",
                            display(&a.path),
                            a.original,
                            b.lines.len(),
                            if b.shallow {
                                "Shallow · incomplete"
                            } else if a.boundary {
                                "History boundary"
                            } else {
                                "Git attribution"
                            }
                        ),
                    )
                    .px(SM)
                    .pb(SM),
                )
        } else {
            pane = pane.child(meta(t, "Empty file"))
        }
        pane
    }
}

#[cfg(test)]
mod tests {
    use super::Shell;
    use crate::{Session, repository::support::Fixture};
    use flux_ui::Theme;
    use gpui::TestAppContext;
    #[gpui::test]
    fn investigate_history(cx: &mut TestAppContext) {
        let f = Fixture::new();
        for text in ["first\n", "first\nsecond\n", "first\nthird\n"] {
            f.write("a", text);
            f.commit()
        }
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked();
        for key in ["f3", "i", "down"] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked()
        }
        cx.update(|_, cx| {
            let l = v
                .read(cx)
                .history
                .desk
                .as_ref()
                .unwrap()
                .lab
                .as_ref()
                .unwrap();
            assert_eq!(l.selected, 1);
            assert_eq!(l.source.as_ref().unwrap().lines.len(), 2)
        });
        for key in ["f", "escape", "end", "g", "s", "enter"] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked()
        }
        cx.update(|_, cx| {
            assert!(
                v.read(cx)
                    .history
                    .desk
                    .as_ref()
                    .unwrap()
                    .lab
                    .as_ref()
                    .unwrap()
                    .session
                    .as_ref()
                    .unwrap()
                    .1
                    .active
            )
        });
        for key in ["g", "escape"] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked()
        }
        cx.update(|_, cx| {
            assert!(
                v.read(cx)
                    .history
                    .desk
                    .as_ref()
                    .unwrap()
                    .lab
                    .as_ref()
                    .unwrap()
                    .session
                    .as_ref()
                    .unwrap()
                    .1
                    .marks()
                    .is_empty()
            )
        });
    }
}
