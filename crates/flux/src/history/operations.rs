mod analysis;
mod rewrite;
use super::Action;
use super::{
    view::{control, meta},
    *,
};
use flux_git::advanced::{Layer, Movement, Preview, Request};

pub(super) struct Desk {
    lab: Option<analysis::Lab>,
    summary: Option<(String, Preview, bool)>,
    rewrite: Option<rewrite::Planner>,
    page: Action,
    rows: Vec<Movement>,
    selected: usize,
    truncated: bool,
    input: Entity<Input>,
    filter: Entity<Input>,
    include: bool,
    observation: Option<(String, flux_git::advanced::Observation)>,
    retire: Option<Movement>,
    stash: Option<flux_git::advanced::Stash>,
    preview: Option<(Arc<Catalog>, Preview)>,
}
impl Desk {
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        self.rewrite.as_ref().is_some_and(|p| p.unsaved(cx))
    }
    fn new(page: Action, cx: &mut Context<Shell>) -> Self {
        Self {
            lab: None,
            summary: None,
            rewrite: None,
            page,
            rows: vec![],
            selected: 0,
            truncated: false,
            input: cx.new(|cx| {
                Input::new(
                    Field::Single,
                    if page == Action::Reflog {
                        "Local branch (blank for HEAD)"
                    } else {
                        "Optional stash message"
                    },
                    cx,
                )
            }),
            filter: cx.new(|cx| Input::new(Field::Search, "Message, ID or actor", cx)),
            include: false,
            retire: None,
            observation: None,
            stash: None,
            preview: None,
        }
    }
}
impl Shell {
    pub(super) fn desk_available(&self, a: Action) -> bool {
        let h = &self.history;
        let Some(d) = &h.desk else { return false };
        if self.review.comparing()
            || h.busy
            || d.preview.is_some()
            || d.retire.is_some()
            || self.branches.writing
        {
            return false;
        }
        let selected = d.rows.get(d.selected).is_some();
        match a {
            Action::ReloadLog => {
                matches!(d.page, Action::Stashes | Action::Reflog | Action::Ledger)
            }
            Action::VerifyRecord => selected && d.page == Action::Ledger,
            Action::Recover => selected,
            Action::SaveStash => d.page == Action::Stashes,
            _ => selected && d.page == Action::Stashes,
        }
    }
    pub(super) fn desk_action(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        use Action::*;
        let Some(d) = &self.history.desk else { return };
        if a == ReloadLog {
            return self.load_desk(cx);
        }
        if a == SaveStash {
            return self.plan(
                Request::Save {
                    message: d.input.read(cx).value().into(),
                    untracked: d.include,
                },
                cx,
            );
        }
        let Some(row) = d.rows.get(d.selected) else {
            return;
        };
        let id = row.id.clone();
        match a {
            VerifyRecord => {
                let Some((_, snap)) = self.repo.current.clone() else {
                    return;
                };
                let reference = row.reference.clone();
                self.history_job(
                    cx,
                    move |c| {
                        let observation =
                            Catalog::inspect(snap, &c)?.observe_record(&reference, &id, &c)?;
                        Ok((reference, observation))
                    },
                    |s, v, _| {
                        if let Some(d) = &mut s.history.desk {
                            d.observation = Some(v)
                        }
                    },
                )
            }
            ApplyStash | PopStash => self.plan(
                Request::Apply {
                    id,
                    index: a == PopStash,
                    pop: a == PopStash,
                },
                cx,
            ),
            DropStash => self.plan(Request::Drop(id), cx),
            InspectStash => self.desk_diff(id, Some(Layer::Combined), None, cx),
            Recover => self.branch_at(crate::branches::Action::Create, id, w, cx),
            _ => {}
        }
    }

    pub(super) fn advanced_action(&mut self, page: Action, w: &mut Window, cx: &mut Context<Self>) {
        use Action::*;
        let h = &mut self.history;
        if page == Action::Rewrite {
            if let Some(v) = &h.selection {
                let first = v.id.clone();
                self.start_rewrite(first, w, cx)
            }
            return;
        }
        let mut request = None;
        if matches!(page, Queue | Pick | Revert | Mixed | Soft) {
            let Some(v) = &h.selection else { return };
            let id = v.id.clone();
            if page == Queue {
                if let Some(i) = h.queue.iter().position(|k| k == &id) {
                    h.queue.remove(i);
                } else if h.queue.len() < 16 {
                    h.queue.push(id)
                } else {
                    h.error = Some("Queue limit reached (16)")
                };
                cx.notify();
                return;
            }
            let ids = if h.queue.is_empty() {
                vec![id.clone()]
            } else {
                h.queue.clone()
            };
            request = Some(match page {
                Pick => Request::Pick(ids),
                Revert => Request::Revert(ids),
                Soft => Request::Soft(id),
                _ => Request::Mixed(id),
            });
        }
        h.reset(cx);
        h.active = true;
        h.desk = Some(Desk::new(page, cx));
        w.focus(&h.focus, cx);
        if let Some(req) = request {
            self.plan(req, cx)
        } else {
            self.load_desk(cx)
        }
    }
    fn load_desk(&mut self, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let Some(d) = &mut self.history.desk else {
            return;
        };
        d.rows.clear();
        d.observation = None;
        d.stash = None;
        d.selected = 0;
        d.preview = None;
        self.history.scroll = Default::default();
        let page = d.page;
        let query = d.filter.read(cx).value().to_lowercase();
        let branch = d.input.read(cx).value().to_owned();
        self.history_job(
            cx,
            move |c| {
                let a = Catalog::inspect(snap, &c)?;
                let (mut rows, cut) = match page {
                    Action::Ledger => (
                        a.records(&c)?
                            .into_iter()
                            .map(|r| Movement {
                                message: format!("{} · {}", r.operation, r.outcome),
                                time: (r.started / 1_000_000_000).to_string(),
                                id: r.saved,
                                previous: r.target,
                                actor: "Flux recovery point".into(),
                                reference: r.reference,
                            })
                            .collect(),
                        false,
                    ),
                    _ => {
                        let reference = if page == Action::Stashes {
                            "refs/stash".into()
                        } else if branch.is_empty() {
                            "HEAD".into()
                        } else {
                            format!("refs/heads/{branch}")
                        };
                        let m = a.movements(&reference, &c)?;
                        (m.rows, m.truncated)
                    }
                };
                if !query.is_empty() {
                    rows.retain(|r| {
                        [&r.message, &r.actor, &r.previous, &r.id]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&query))
                    })
                }
                Ok((rows, cut))
            },
            |s, (rows, cut), _| {
                if let Some(d) = &mut s.history.desk {
                    d.rows = rows;
                    d.truncated = cut
                }
            },
        )
    }
    fn plan(&mut self, r: Request, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        self.history_job(
            cx,
            move |c| {
                let a = Arc::new(Catalog::inspect(snap, &c)?);
                let p = a.prepare(r, &c)?;
                Ok((a, p))
            },
            |s, p, _| {
                if let Some(d) = &mut s.history.desk {
                    d.preview = Some(p)
                }
            },
        )
    }
    fn publish_plan(&mut self, cx: &mut Context<Self>) {
        if self.review.comparing()
            || self.branches.writing
            || self.sync.busy()
            || self.review.writing()
        {
            return;
        }
        let Some(d) = self.history.desk.as_mut() else {
            return;
        };
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let checkpoint = d.rewrite.as_mut().and_then(|v| v.saved.take());
        let retire = d.retire.take();
        let plan = d.preview.take();
        let dir = snap.location.git_dir.clone();
        let c = Cancel::default();
        self.branches.writing = true;
        self.branches.stop = Some((dir.clone(), c.clone()));
        self.history.queue.clear();
        self.history.leave(cx);
        let task = cx.background_spawn(async move {
            if let Some(r) = retire {
                let a = Catalog::inspect(snap, &c)?;
                let record = a
                    .records(&c)?
                    .into_iter()
                    .find(|v| v.reference == r.reference && v.saved == r.id)
                    .ok_or(Issue::Missing)?;
                a.release_record(&record, &c)?;
                Ok(None)
            } else if let Some((a, p)) = plan
                && a.snapshot().location == snap.location
            {
                let v = a.execute(&p, &c)?;
                let summary = if matches!(p.request(), Request::Rebase(_)) {
                    let cleanup = checkpoint.is_none_or(|cp| {
                        rewrite::directory(&a)
                            .and_then(|dir| a.store_checkpoint(&dir, cp, true))
                            .is_ok()
                    });
                    Some((v.tip.clone(), p, cleanup))
                } else {
                    None
                };
                Ok(Some((v, summary)))
            } else {
                Err(Issue::Missing)
            }
        });
        cx.spawn(async move |weak, cx| {
            let mut result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.branches.writing = false;
                s.branches.stop = None;
                if let Ok(Some((_, summary))) = &mut result
                    && summary.is_some()
                    && s.repo
                        .current
                        .as_ref()
                        .is_some_and(|v| v.1.location.git_dir == dir)
                    && !s.history.active
                {
                    let mut d = Desk::new(Action::Rewrite, cx);
                    d.summary = summary.take();
                    s.history.desk = Some(d);
                    s.history.active = true;
                }
                s.lib.message = Some(
                    match result {
                        Ok(None) => "Recovery point released",
                        Ok(Some((v, _))) if v.late_cancel => {
                            "Completed before cancellation · see Recovery"
                        }
                        Ok(_) => "Operation complete · recovery point retained",
                        Err(e) => e.message(),
                    }
                    .into(),
                );
                if s.repo
                    .current
                    .as_ref()
                    .is_some_and(|v| v.1.location.git_dir == dir)
                {
                    s.refresh(Refresh::Full, cx)
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn desk_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let h = &mut self.history;
        let Some(d) = &mut h.desk else { return false };
        if d.lab.is_some() {
            return self.lab_key(key, w, cx);
        }
        if d.rewrite.is_some() && d.preview.is_none() {
            return self.rewrite_key(key, w, cx);
        }
        if key == "escape" {
            if d.preview.take().is_none() && d.retire.take().is_none() {
                h.leave(cx)
            }
            w.focus(&h.focus, cx);
            cx.notify();
            return true;
        }
        if key == "enter" && d.filter.focus_handle(cx).is_focused(w) {
            w.focus(&h.focus, cx);
            self.load_desk(cx);
            return true;
        }
        if !h.focus.is_focused(w) || d.preview.is_some() || d.retire.is_some() {
            return false;
        }
        match key {
            "up" => d.selected = d.selected.saturating_sub(1),
            "down" => d.selected = (d.selected + 1).min(d.rows.len().saturating_sub(1)),
            "/" => {
                w.focus(&d.filter.focus_handle(cx), cx);
                return true;
            }
            _ => return false,
        }
        h.scroll.scroll_to_item(d.selected, ScrollStrategy::Top);
        cx.notify();
        true
    }
    pub(super) fn desk_view(&self, d: &Desk, t: Theme, cx: &mut Context<Self>) -> Div {
        let h = &self.history;
        if let Some(lab) = &d.lab {
            return self.lab_view(lab, t, cx);
        }
        let mut bar = row().px(SM).h(BAR);
        for (label, page) in [
            ("Stashes", Action::Stashes),
            ("Reflog", Action::Reflog),
            ("Recovery", Action::Ledger),
        ] {
            bar = bar.child(
                control(t, label, cx, move |s, w, cx| s.timeline(page, w, cx))
                    .when(page == d.page, |e| e.text_color(t.accent).bg(t.secondary)),
            )
        }
        bar = bar.child(control(t, "Graph", cx, |s, w, cx| s.toggle_history(w, cx)));
        let mut pane = column()
            .min_h_0()
            .flex_1()
            .gap_0()
            .child(bar)
            .child(divider(t));
        if let Some((tip, p, cleaned)) = &d.summary {
            let mut content = column()
                .p(MD)
                .child("Rebase complete")
                .child(meta(t, format!("Original   {}", p.head())))
                .child(meta(t, format!("New tip   {tip}")))
                .child("Original history retained in Recovery · no remote changes");
            if !cleaned {
                content = content.child(
                    meta(
                        t,
                        "Checkpoint cleanup failed. Reopen and inspect before deleting.",
                    )
                    .text_color(t.warning),
                )
            }
            for (old, new) in p.mapping() {
                content = content.child(meta(
                    t,
                    format!("{old} → {}", new.as_deref().unwrap_or("Dropped")),
                ))
            }
            return pane.child(content.id("rebase-result").overflow_y_scroll());
        }
        if let Some(r) = &d.retire {
            return pane.child(column().p(MD).child("Release this recovery point?").child(display(&r.message)).child(display(&r.id)).child(meta(t,"Git may later discard unreachable objects. Keep a branch first if needed.").text_color(t.warning)).child(row().child(control(t,"Cancel",cx,|s,w,cx|{s.desk_key("escape",w,cx);})).child(control(t,"Release permanently",cx,|s,_,cx|s.publish_plan(cx)))));
        }
        if let Some((_, p)) = &d.preview {
            let note = match p.request() {
                Request::Rebase(_) => {
                    "Rewrite local history and update files. Published commits may diverge. No push will run."
                }
                Request::Soft(_) => {
                    "Move the branch only. Keep index and files. Published history may diverge."
                }
                Request::Mixed(_) => {
                    "Move the branch and replace the index. Keep disk files. Published history may diverge."
                }
                Request::Save {
                    untracked: true, ..
                } => {
                    "Store staged, unstaged and non-ignored untracked files. Remove saved changes from disk."
                }
                Request::Save { .. } => "Store and clear tracked changes, including the index.",
                Request::Drop(_) => {
                    "Remove the sole stash entry. The recovery ref retains its contents."
                }
                Request::Apply { pop: true, .. } => {
                    "Restore files then remove the stash after verification."
                }
                Request::Apply { .. } => "Restore files and retain the stash.",
                _ => "Publish new commits in the order below. Update branch, index and worktree.",
            };
            let mut body = column()
                .p(MD)
                .child(format!(
                    "{}   ·   {}",
                    p.request().label(),
                    display(p.branch())
                ))
                .child(meta(t, format!("HEAD  {}", p.head())))
                .child(meta(t, format!("Result tree  {}", p.result_tree())))
                .child(meta(t, note).text_color(t.warning));
            match p.request() {
                Request::Rebase(r) => {
                    body = body.child(meta(t, format!("Onto  {}", r.onto)));
                    for v in &r.rows {
                        body = body.child(meta(
                            t,
                            format!(
                                "{:?}   {}   {}",
                                v.action,
                                v.id,
                                display(v.message.lines().next().unwrap_or(""))
                            ),
                        ))
                    }
                    body = body.child(divider(t)).child("Proposed mapping");
                    for (old, new) in p.mapping() {
                        body = body.child(meta(
                            t,
                            format!("{old} → {}", new.as_deref().unwrap_or("Dropped")),
                        ))
                    }
                    body = body.child("Commit messages and authors");
                }
                Request::Soft(id) | Request::Mixed(id) | Request::Drop(id) => {
                    body = body.child(format!("Target  {id}"))
                }
                Request::Apply { id, index, .. } => {
                    body = body.child(format!("Stash  {id}   ·   restore index {index}"))
                }
                _ => {}
            }
            body = body.child(meta(
                t,
                format!(
                    "Committer  {}  ·  a local recovery ref will be retained",
                    display(&p.identity().committer.name)
                ),
            ));
            for step in p.steps() {
                body = body
                    .child(format!(
                        "{}   {}",
                        step.id,
                        display(step.message.trim_end())
                    ))
                    .child(meta(t, display(&step.author)))
            }
            body = body.child(format!("{} affected paths", p.paths().len()));
            for path in p.paths() {
                body = body.child(meta(t, display(path)))
            }

            return pane
                .child(divider(t))
                .child(
                    row()
                        .p(SM)
                        .child(control(t, "Cancel", cx, |s, w, cx| {
                            s.desk_key("escape", w, cx);
                        }))
                        .child(
                            control(t, "Confirm operation", cx, |s, _, cx| s.publish_plan(cx))
                                .text_color(t.warning),
                        ),
                )
                .child(body.flex_1().min_h_0().id("plan").overflow_y_scroll());
        }
        if h.busy {
            return pane.child(row().p(MD).child("Checking repository…").child(control(
                t,
                "Cancel",
                cx,
                |s, _, _| s.history.job.cancel(),
            )));
        }
        if let Some(err) = h.error {
            pane = pane.child(meta(t, err).text_color(t.warning).p(SM))
        }
        if let Some(r) = &d.rewrite {
            return pane.child(self.rewrite_view(r, t, cx));
        }
        if !matches!(d.page, Action::Stashes | Action::Reflog | Action::Ledger) {
            return pane.child(meta(t, "Return to Graph to select commits.").p(MD));
        }
        let mut search = row()
            .p(SM)
            .child(div().flex_1().min_w_0().child(d.filter.clone()));
        if d.page == Action::Reflog {
            search = search.child(div().flex_1().min_w_0().child(d.input.clone()))
        }
        pane = pane.child(search.child(control(t, "Search / reload", cx, |s, _, cx| {
            s.load_desk(cx)
        })));
        if d.page == Action::Stashes {
            pane = pane.child(
                row()
                    .px(SM)
                    .pb(SM)
                    .child(div().flex_1().min_w_0().child(d.input.clone()))
                    .child(control(
                        t,
                        if d.include {
                            "✓ Untracked"
                        } else {
                            "+ Untracked"
                        },
                        cx,
                        |s, _, _| {
                            if let Some(d) = &mut s.history.desk {
                                d.include = !d.include
                            }
                        },
                    ))
                    .child(control(t, "Save stash…", cx, |s, _, cx| {
                        if let Some(d) = &s.history.desk {
                            s.plan(
                                Request::Save {
                                    message: d.input.read(cx).value().into(),
                                    untracked: d.include,
                                },
                                cx,
                            )
                        }
                    })),
            )
        }
        let weak = cx.weak_entity();
        let list = uniform_list("movements", d.rows.len(), move |range, _, cx| {
            let Some(v) = weak.upgrade() else {
                return vec![];
            };
            let Some(d) = &v.read(cx).history.desk else {
                return vec![];
            };
            range
                .filter_map(|i| {
                    let r = d.rows.get(i)?;
                    let v = v.clone();
                    Some(
                        item(t, ("movement", i), d.selected == i, move |_, w, cx| {
                            v.update(cx, |s, cx| {
                                if let Some(d) = &mut s.history.desk {
                                    d.selected = i;
                                    w.focus(&s.history.focus, cx);
                                    cx.notify()
                                }
                            })
                        })
                        .w_full()
                        .child(
                            meta(t, r.id.chars().take(9).collect::<String>()).typeface(Type::Key),
                        )
                        .child(div().min_w_0().truncate().child(display(&r.message))),
                    )
                })
                .collect()
        })
        .track_scroll(&h.scroll)
        .flex_1()
        .min_h_0();
        let mut body = row()
            .gap_0()
            .items_stretch()
            .min_h_0()
            .flex_1()
            .child(column().min_w_0().flex_1().child(list));
        if let Some(r) = d.rows.get(d.selected) {
            let mut detail = column()
                .p(MD)
                .child(display(&r.message))
                .child(meta(t, display(&r.actor)))
                .child(meta(t, format!("Unix time  {}", display(&r.time))))
                .child(meta(
                    t,
                    if d.page == Action::Ledger {
                        "Protected object"
                    } else {
                        "Object"
                    },
                ))
                .child(display(&r.id));
            let key = r.id.clone();
            detail = detail.child(control(t, "Copy ID", cx, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(key.clone()))
            }));
            let key = r.id.clone();
            detail = detail.child(control(t, "Show in graph", cx, move |s, _, cx| {
                s.history.desk = None;
                s.navigate(
                    Query {
                        scope: Scope::Tip(key.clone()),
                        ..Default::default()
                    },
                    cx,
                )
            }));
            let key = r.id.clone();
            detail = detail.child(control(
                t,
                "Create recovery branch…",
                cx,
                move |s, w, cx| s.branch_at(crate::branches::Action::Create, key.clone(), w, cx),
            ));
            if d.page == Action::Stashes {
                let key = r.id.clone();
                detail = detail.child(control(
                    t,
                    "Apply with conflicts…",
                    cx,
                    move |s, _, cx| {
                        s.manual_preview(flux_git::conflict::Manual::Stash, key.clone(), cx)
                    },
                ));
                if let Some(stash) = d.stash.as_ref().filter(|x| x.id == r.id) {
                    let base = stash.base.clone();
                    detail = detail
                        .child(display(&stash.subject))
                        .child(meta(
                            t,
                            format!(
                                "Base  {} · Index  {} · Untracked {}",
                                stash.base,
                                stash.index,
                                stash.extra.is_some()
                            ),
                        ))
                        .child(control(
                            t,
                            "Branch at stash base…",
                            cx,
                            move |s, w, cx| {
                                s.branch_at(crate::branches::Action::Create, base.clone(), w, cx)
                            },
                        ));
                } else {
                    let id = r.id.clone();
                    detail =
                        detail.child(control(t, "Inspect stash parents", cx, move |s, _, cx| {
                            let Some((_, snap)) = s.repo.current.clone() else {
                                return;
                            };
                            let id = id.clone();
                            s.history_job(
                                cx,
                                move |c| Catalog::inspect(snap, &c)?.stash(&id, &c),
                                |s, v, _| {
                                    if let Some(d) = &mut s.history.desk {
                                        d.stash = Some(v)
                                    }
                                },
                            )
                        }))
                }
                for (label, l) in [
                    ("Tracked diff", Layer::Combined),
                    ("Staged diff", Layer::Staged),
                    ("Unstaged diff", Layer::Unstaged),
                    ("Untracked files", Layer::Untracked),
                ] {
                    let key = r.id.clone();
                    detail = detail.child(control(t, label, cx, move |s, _, cx| {
                        s.desk_diff(key.clone(), Some(l), None, cx)
                    }))
                }
                for (label, index, pop) in [
                    ("Apply…", false, false),
                    ("Apply with index…", true, false),
                    ("Pop with index…", true, true),
                ] {
                    let id = r.id.clone();
                    detail = detail.child(control(t, label, cx, move |s, _, cx| {
                        s.plan(
                            Request::Apply {
                                id: id.clone(),
                                index,
                                pop,
                            },
                            cx,
                        )
                    }))
                }
                let key = r.id.clone();
                detail = detail.child(
                    control(t, "Drop stash…", cx, move |s, _, cx| {
                        s.plan(Request::Drop(key.clone()), cx)
                    })
                    .text_color(t.warning),
                )
            } else {
                if d.page == Action::Ledger {
                    detail = detail.child(control(t, "Verify current state", cx, |s, w, cx| {
                        s.timeline(Action::VerifyRecord, w, cx)
                    }));
                    if let Some((_, o)) = d.observation.as_ref().filter(|v| v.0 == r.reference) {
                        detail=detail.child(meta(t,format!("Last check · HEAD {} · matches target {} · index {} · {} changed paths · saved ID in recent stashes {}",o.head,o.matches_target,o.index_tree,o.changed_paths,o.listed_stash)));
                    }
                }
                if d.page == Action::Ledger && r.message.ends_with(" · complete") {
                    let r = r.clone();
                    detail = detail.child(control(
                        t,
                        "Release recovery point…",
                        cx,
                        move |s, _, _| {
                            if let Some(d) = &mut s.history.desk {
                                d.retire = Some(r.clone())
                            }
                        },
                    ));
                }
                let prev = r.previous.clone();
                let key = r.id.clone();
                detail = detail
                    .child(meta(
                        t,
                        if d.page == Action::Ledger {
                            "Recorded target"
                        } else {
                            "Previous object"
                        },
                    ))
                    .child(display(&prev));
                if !prev.bytes().all(|v| v == b'0') {
                    let target = prev.clone();
                    detail = detail.child(control(
                        t,
                        if d.page == Action::Ledger {
                            "Branch at target…"
                        } else {
                            "Branch at previous object…"
                        },
                        cx,
                        move |s, w, cx| {
                            s.branch_at(crate::branches::Action::Create, target.clone(), w, cx)
                        },
                    ));
                    detail = detail.child(control(t, "Compare objects", cx, move |s, _, cx| {
                        s.desk_diff(key.clone(), None, Some(prev.clone()), cx)
                    }))
                }
            }
            body = body.child(
                div()
                    .relative()
                    .w(relative(0.46))
                    .bg(t.panel)
                    .border_l_1()
                    .border_color(t.divider)
                    .child(
                        detail
                            .absolute()
                            .inset_0()
                            .id(("movement-detail", d.selected))
                            .overflow_y_scroll(),
                    ),
            )
        } else {
            body = body.child(meta(t, "No matching entries").p(LG))
        }
        pane.child(divider(t)).child(body).child(divider(t)).child(
            meta(
                t,
                format!(
                    "Entries  {}{}    ↑ ↓  Select     /  Search     Esc  Changes",
                    d.rows.len(),
                    if d.truncated {
                        " · recent slice only"
                    } else {
                        ""
                    }
                ),
            )
            .p(SM),
        )
    }
    fn desk_diff(
        &mut self,
        key: String,
        l: Option<Layer>,
        previous: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        self.history_job(
            cx,
            move |c| {
                let a = Arc::new(Catalog::inspect(snap, &c)?);
                if let Some(l) = l {
                    Ok(Arc::new(a.stash_diff(&key, l, &c)?))
                } else {
                    Ok(
                        a.compare(&previous.ok_or(Issue::Missing)?, &key, false, &c)?
                            .delta,
                    )
                }
            },
            |s, v, cx| {
                if v.files.is_empty() {
                    s.history.error = Some("No changed paths")
                } else {
                    s.show_delta(v, 0, cx)
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Shell};
    use crate::{Session, repository::support::Fixture};
    use flux_ui::Theme;
    use gpui::TestAppContext;
    #[gpui::test]
    fn movement_navigation(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("file", "a");
        f.commit();
        f.write("file", "b");
        f.commit();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("shift-f3");
        cx.run_until_parked();
        cx.update(|w, cx| {
            v.update(cx, |s, cx| {
                assert!(s.timeline_available(Action::SaveStash));
                assert!(!s.timeline_available(Action::PopStash));
                s.timeline(Action::Reflog, w, cx)
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let s = v.read(cx);
            let d = s.history.desk.as_ref().unwrap();
            assert_eq!(d.rows.len(), 2);
            assert_eq!(d.selected, 1);
            assert!(s.timeline_available(Action::Recover))
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|_, cx| assert!(!v.read(cx).history.active));
    }
}
