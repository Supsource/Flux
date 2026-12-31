//! Conflict workspace shares the history worker generation and repository writer gate.
use super::{
    view::{control, meta},
    *,
};
use flux_git::{
    Repository,
    conflict::{self, Action as Write, Choice, Document, Finish, Resolution, Review, Workspace},
    mutation::Failure,
};
pub(super) struct Buffer {
    saved: Option<(conflict::Draft, bool)>,
    doc: Arc<Document>,
    input: Entity<Input>,
}
impl Buffer {
    fn dirty(&self, cx: &App) -> bool {
        self.doc.editable()
            && self.input.read(cx).value().as_bytes() != self.doc.working().unwrap_or_default()
    }
}
#[derive(Clone, Copy)]
enum Pick {
    Draft,
    Side(usize),
    Disk,
}
enum Confirmation {
    Start(Arc<Catalog>, Box<conflict::ManualPlan>),
    File(Pick, Write),
    Operation(Arc<Review>, Finish),
    DeleteDraft,
    Discard,
}
pub(super) struct Editor {
    workspace: Option<Arc<Workspace>>,
    files: Vec<PathBuf>,
    selected: usize,
    region: usize,
    scroll: [UniformListScrollHandle; 3],
    buffer: Option<usize>,
    confirm: Option<Confirmation>,
    message: Entity<Input>,
    search: Entity<Input>,
}
impl Panel {
    pub(crate) fn has_unsaved_work(&self, cx: &App) -> bool {
        self.drafts.iter().any(|v| v.dirty(cx)) || self.desk.as_ref().is_some_and(|d| d.unsaved(cx))
    }
    pub(crate) fn warn_drafts(&mut self, cx: &App) -> bool {
        let warn = !self.discard_warning && self.has_unsaved_work(cx);
        self.discard_warning = warn;
        warn
    }
}
#[derive(Clone, Copy)]
enum DraftAction {
    Read,
    Save,
    Delete,
}
impl Shell {
    fn manage_draft(&mut self, action: DraftAction, cx: &mut Context<Self>) {
        let Some(i) = self.history.editor.as_ref().and_then(|e| e.buffer) else {
            return;
        };
        let Some(buf) = self.history.drafts.get(i) else {
            return;
        };
        let doc = buf.doc.clone();
        let revision = buf.saved.as_ref().map_or(0, |(d, _)| d.revision());
        let content =
            matches!(action, DraftAction::Save).then(|| buf.input.read(cx).value().to_owned());
        self.history_job(
            cx,
            move |c| {
                c.check()?;
                let dir = flux_core::Storage::discover()
                    .map_err(|_| Failure::Recovery)?
                    .recovery_dir()
                    .with_file_name("resolution-v1");
                if !matches!(action, DraftAction::Read) {
                    doc.write_draft(&dir, revision, content)?
                }
                Ok(doc.read_draft(&dir)?)
            },
            move |s, saved, _| {
                if let Some(buf) = s.history.drafts.get_mut(i) {
                    s.lib.message = Some(
                        match &saved {
                            None => "No saved draft for this path",
                            Some((_, true)) => "Local draft available",
                            Some(_) => "Stale draft retained for review",
                        }
                        .into(),
                    );
                    buf.saved = saved
                }
            },
        )
    }
    pub(crate) fn open_conflicts(&mut self, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        if self.review.comparing() || self.branches.writing {
            return;
        }
        let dir = snap.location.clone();
        self.prepare_editor(cx);
        self.history_job(
            cx,
            move |c| {
                let fresh = Repository::open(&dir.root, &c)?.snapshot(0, Default::default(), &c)?;
                if fresh.location != dir {
                    return Err(Issue::Missing);
                }
                let w = Arc::new(Workspace::inspect(fresh.into(), &c)?);
                let paths = w.files().keys().cloned().collect::<Vec<_>>();
                Ok((w, paths))
            },
            |s, (w, files), cx| {
                if let Some(e) = &mut s.history.editor {
                    e.workspace = Some(w);
                    e.files = files;
                    if !e.files.is_empty() {
                        s.open_resolution(0, cx)
                    }
                }
            },
        )
    }
    fn open_resolution(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(e) = &mut self.history.editor else {
            return;
        };
        let Some((path, w)) = e.files.get(i).cloned().zip(e.workspace.clone()) else {
            return;
        };
        e.selected = i;
        e.region = 0;
        e.scroll = Default::default();
        e.buffer = None;
        e.confirm = None;
        self.history.drafts.retain(|v| v.dirty(cx));
        self.history_job(
            cx,
            move |c| Ok(Arc::new(w.open(&path, &c)?)),
            |s, doc, cx| {
                let h = &mut s.history;
                let Some(e) = &mut h.editor else { return };
                if let Some(i) = h.drafts.iter().position(|v| v.doc.same_input(&doc)) {
                    h.drafts[i].doc=doc;e.buffer = Some(i);
                    return;
                }
                if let Some(i)=h.drafts.iter().position(|v|v.doc.same_path(&doc)){
                    h.error=Some("External state changed. Copy your unsaved result before discarding and reloading.");e.buffer=Some(i);return
                }
                if h.drafts.len() >= 8 {
                    h.error = Some("Eight drafts retained. Save or discard a draft first.");
                    return;
                }
                let text = if doc.editable() {
                    doc.working()
                        .and_then(|v| std::str::from_utf8(v).ok())
                        .unwrap_or("")
                } else {
                    ""
                };
                let input = cx.new(|cx| Input::document(text, cx));
                cx.subscribe(&input, |s, _, _: &Edited, cx| {
                    s.history.discard_warning = false;
                    cx.notify()
                })
                .detach();
                e.buffer = Some(h.drafts.len());
                h.drafts.push(Buffer { doc, input,saved:None });
            },
        )
    }
    fn resolution_choice(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let h = &mut self.history;
        let Some(e) = &mut h.editor else { return };
        let Some(buf) = e.buffer.and_then(|v| h.drafts.get(v)) else {
            return;
        };
        let Some(region) = buf.doc.regions().get(e.region) else {
            return;
        };
        match region.apply(buf.input.read(cx).value(), choice) {
            Ok(text) => {
                buf.input.update(cx, |v, cx| v.set_value(&text, w, cx));
                if let Some(next) = buf
                    .doc
                    .regions()
                    .iter()
                    .position(|v| v.locate(&text).is_some())
                {
                    e.region = next;
                    reveal(e, buf, w, cx)
                }
                h.error = None;
                w.focus(&buf.input.focus_handle(cx), cx)
            }
            Err(_) => {
                h.error = Some("Block changed, ambiguous or too large. Edit the result manually.")
            }
        }
    }
    fn finish_preview(&mut self, a: Finish, cx: &mut Context<Self>) {
        let Some(ws) = self
            .history
            .editor
            .as_ref()
            .and_then(|e| e.workspace.clone())
        else {
            return;
        };
        self.history_job(
            cx,
            move |c| Ok(Arc::new(ws.review(a, &c)?)),
            move |s, r, cx| {
                if let Some(e) = &mut s.history.editor {
                    e.message.update(cx, |i, _| {
                        i.initialize(&format!("{:?} {}", r.operation, &r.source[..10]))
                    });
                    e.confirm = Some(Confirmation::Operation(r, a))
                }
            },
        )
    }
    fn commit_resolution(&mut self, cx: &mut Context<Self>) {
        if self.branches.writing
            || self.review.writing()
            || self.sync.busy()
            || self.review.comparing()
        {
            return;
        }
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let dir = snap.location.git_dir.clone();
        let h = &mut self.history;
        let Some(e) = &mut h.editor else { return };
        let Some(confirm) = e.confirm.take() else {
            return;
        };
        let c = Cancel::default();
        let token = c.clone();
        let input = e.buffer;
        let generation = h.generation;
        let task = match confirm {
            Confirmation::Start(cat, p) => cx.background_spawn(async move {
                cat.start_manual(&p, &token).map_err(|e| match e {
                    Issue::Local(v) => v,
                    Issue::Uncertain => Failure::Unknown,
                    _ => Failure::Stale,
                })
            }),
            Confirmation::DeleteDraft => {
                self.manage_draft(DraftAction::Delete, cx);
                return;
            }
            Confirmation::Discard => {
                if let Some(i) = input {
                    h.drafts.remove(i);
                }
                return self.open_conflicts(cx);
            }
            Confirmation::File(pick, a) => {
                let Some(buf) = input.and_then(|i| h.drafts.get(i)) else {
                    return;
                };
                let doc = buf.doc.clone();
                let choice = match pick {
                    Pick::Draft => Resolution::Text(buf.input.read(cx).value().into()),
                    Pick::Side(1) => Resolution::Current,
                    Pick::Side(_) => Resolution::Incoming,
                    Pick::Disk => Resolution::Working,
                };
                cx.background_spawn(async move {
                    let root = flux_core::Storage::discover()
                        .map_err(|_| Failure::Recovery)?
                        .recovery_dir();
                    let drafts = root.with_file_name("resolution-v1");
                    let saved = doc.read_draft(&drafts).ok().flatten();
                    doc.publish(choice, a, &root, &token)?;
                    if let Some((draft, true)) = saved
                        && doc.write_draft(&drafts, draft.revision(), None).is_err()
                    {
                        return Err(Failure::Partial);
                    }
                    Ok(())
                })
            }
            Confirmation::Operation(p, _) => {
                let Some(ws) = e.workspace.clone() else {
                    return;
                };
                let msg = e.message.read(cx).value().to_owned();
                cx.background_spawn(async move { ws.finish(&p, &msg, &token) })
            }
        };
        self.branches.writing = true;
        self.branches.stop = Some((dir.clone(), c));
        h.busy = true;
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.branches.writing = false;
                s.branches.stop = None;
                if s.repo
                    .current
                    .as_ref()
                    .is_some_and(|v| v.1.location.git_dir == dir)
                {
                    s.lib.message = Some(
                        match result {
                            Ok(()) => "Verified Git state after resolution action",
                            Err(e) => e.message(),
                        }
                        .into(),
                    );
                    if s.history.generation == generation {
                        s.history.busy = false;
                        if result.is_ok() {
                            if let Some(i) = input {
                                s.history.drafts.remove(i);
                            }
                            s.open_conflicts(cx)
                        } else {
                            s.history.error = result.err().map(|e| e.message())
                        }
                    }
                    s.refresh(Refresh::Full, cx)
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn resolve_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let h = &mut self.history;
        let Some(e) = &mut h.editor else { return false };
        if key == "escape" {
            if e.confirm.take().is_none() {
                h.leave(cx)
            }
            w.focus(&h.focus, cx);
            cx.notify();
            return true;
        }
        if !h.focus.is_focused(w) || e.confirm.is_some() || h.busy {
            return false;
        }
        match key {
            "up" | "down" => {
                let i = if key == "up" {
                    e.selected.saturating_sub(1)
                } else {
                    e.selected + 1
                };
                self.open_resolution(i, cx)
            }
            "left" | "right" => {
                let n = e
                    .buffer
                    .and_then(|i| h.drafts.get(i))
                    .map_or(0, |v| v.doc.regions().len());
                if n > 0 {
                    e.region = (e.region + if key == "left" { n - 1 } else { 1 }) % n;
                    if let Some(buf) = e.buffer.and_then(|i| h.drafts.get(i)) {
                        reveal(e, buf, w, cx)
                    }
                }
                cx.notify()
            }
            _ => return false,
        }
        true
    }
    pub(super) fn resolve_view(&self, e: &Editor, t: Theme, cx: &mut Context<Self>) -> Div {
        let h = &self.history;
        let op = e.workspace.as_ref().and_then(|w| w.operation());
        let mut bar = row()
            .flex_wrap()
            .min_h(BAR)
            .flex_none()
            .px(SM)
            .child(Icon::Warning.draw(t.warning))
            .child(format!(
                "{}   ·   {} unresolved",
                op.map_or("Index".into(), |v| format!("{v:?}")),
                e.files.len()
            ))
            .child(spacer());
        if !h.busy {
            bar = bar.child(control(t, "Reload", cx, |s, _, cx| s.open_conflicts(cx)))
        }
        let mut pane = column()
            .gap_0()
            .flex_1()
            .min_h_0()
            .child(bar)
            .child(divider(t));
        if let Some(err) = h.error {
            pane = pane.child(meta(t, err).text_color(t.warning).px(MD))
        }
        if h.busy {
            return pane.child(meta(t, "Checking Git state…").p(MD));
        }
        if let Some(a) = &e.confirm {
            let mut body = column().p(MD);
            match a {
                Confirmation::Start(_, p) => {
                    body=body.child(format!("Start {:?} with manual resolution?",p.kind())).child(meta(t,format!("HEAD   {}",p.head()))).child(meta(t,format!("Source   {}",p.source()))).child(display(p.path())).child(meta(t,"Git will update the index and working file. A recovery point is retained. Stash entries are never removed.").text_color(t.warning));
                }
                Confirmation::DeleteDraft => {
                    body = body.child(
                        "Delete the local checkpoint? The current editor contents will stay open.",
                    )
                }
                Confirmation::Discard => body = body.child("Discard this unsaved result?"),
                Confirmation::File(pick, write) => {
                    if let Some(buf) = e.buffer.and_then(|v| h.drafts.get(v)) {
                        body = body.child(display(&buf.doc.path().to_string_lossy()));
                    }
                    if let Pick::Side(n) = pick
                        && e.buffer
                            .and_then(|i| h.drafts.get(i))
                            .is_some_and(|b| b.doc.source(*n).is_none())
                    {
                        body = body.child(
                            meta(t, "Delete the working file and stage its removal.")
                                .text_color(t.warning),
                        )
                    }
                    body=body.child(match pick{Pick::Draft=>"Use edited result",Pick::Side(1)=>"Replace entire file with stage 2",Pick::Side(_)=>"Replace entire file with stage 3",Pick::Disk=>"Use the current disk result, including absence"})
 .child(meta(t,match write{Write::Save=>"Replace working file only. The previous single-file recovery copy will be replaced.",Write::Stage=>"Replace conflict stages in the index only.",Write::SaveAndStage=>"Save and replace conflict stages. Saving replaces the previous recovery copy. Staging can fail separately."}))
                }
                Confirmation::Operation(p, a) => {
                    body = body
                        .child(format!("{:?} · {:?}", a, p.operation))
                        .child(meta(t, format!("HEAD  {}", p.head)))
                        .child(meta(t, format!("Source  {}", p.source)));
                    if *a == Finish::Continue {
                        body = body
                            .child(meta(t, format!("Tree  {}", p.tree)))
                            .child(display(&p.author))
                            .child(e.message.clone())
                    } else {
                        body=body.child("Discard the original conflict checkout and restore the original state?")
                    }
                    body = body.children(
                        p.paths
                            .iter()
                            .map(|path| meta(t, display(&path.to_string_lossy()))),
                    )
                }
            }
            return pane
                .child(
                    body.flex_1()
                        .min_h_0()
                        .id("resolution-confirm")
                        .overflow_y_scroll(),
                )
                .child(
                    row()
                        .p(SM)
                        .child(control(t, "Cancel", cx, |s, _, _| {
                            if let Some(e) = &mut s.history.editor {
                                e.confirm = None
                            }
                        }))
                        .child(
                            control(t, "Confirm", cx, |s, w, cx| {
                                w.focus(&s.history.focus, cx);
                                s.commit_resolution(cx)
                            })
                            .text_color(t.warning),
                        ),
                );
        }
        let Some(ws) = &e.workspace else { return pane };
        if let Some(id) = ws.stash_source() {
            pane = pane.child(meta(t, format!("Stash {} · retained after resolution", id)).px(SM))
        }
        let mut toolbar = row().flex_wrap().px(SM);
        if matches!(
            op,
            Some(
                flux_git::Operation::Merge
                    | flux_git::Operation::CherryPick
                    | flux_git::Operation::Revert
            )
        ) && e.files.is_empty()
        {
            toolbar = toolbar.child(control(t, "Review continuation…", cx, |s, _, cx| {
                s.finish_preview(Finish::Continue, cx)
            }))
        }
        if matches!(
            op,
            Some(
                flux_git::Operation::Merge
                    | flux_git::Operation::CherryPick
                    | flux_git::Operation::Revert
            )
        ) && !e.files.is_empty()
        {
            toolbar = toolbar.child(control(t, "Check safe abort…", cx, |s, _, cx| {
                s.finish_preview(Finish::Abort, cx)
            }))
        }
        if e.files.is_empty() {
            return pane
                .child(
                    meta(
                        t,
                        if op.is_none() {
                            "No unmerged index entries."
                        } else {
                            "Index resolved. Review the staged changes before continuing."
                        },
                    )
                    .p(MD),
                )
                .child(toolbar);
        }
        let weak = cx.weak_entity();
        let list = uniform_list("conflicts", e.files.len(), move |range, _, cx| {
            let Some(view) = weak.upgrade() else {
                return vec![];
            };
            let Some(e) = &view.read(cx).history.editor else {
                return vec![];
            };
            range
                .filter_map(|i| {
                    let path = e.files.get(i)?;
                    let v = view.clone();
                    Some(
                        item(t, ("unmerged", i), i == e.selected, move |_, w, cx| {
                            v.update(cx, |s, cx| {
                                w.focus(&s.history.focus, cx);
                                s.open_resolution(i, cx)
                            })
                        })
                        .w_full()
                        .child(Icon::Warning.draw(t.warning))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(display(&path.to_string_lossy())),
                        ),
                    )
                })
                .collect()
        })
        .flex_1()
        .min_h_0();
        let side = column()
            .w(px(CHANGE_WIDTH))
            .max_w(relative(0.29))
            .bg(t.panel)
            .border_r_1()
            .border_color(t.divider)
            .child(meta(t, "UNMERGED FILES").p(SM))
            .child(list)
            .child(toolbar);
        let mut body = column().flex_1().min_w_0().min_h_0().p(SM);
        if let Some(path) = e.files.get(e.selected)
            && let Some(stages) = ws.files().get(path)
        {
            body = body.child(
                row()
                    .child(div().truncate().child(display(&path.to_string_lossy())))
                    .child(spacer())
                    .child(meta(t, stages.kind())),
            );
            if let Some(buf) = e.buffer.and_then(|i| h.drafts.get(i)) {
                let doc = &buf.doc;
                let names = conflict::labels(op);
                let mut sources = row().items_stretch().h(LINE * 9.).flex_none();
                for n in [1, 0, 2] {
                    let bytes = doc.source(n);
                    let label = names[n];
                    let mut src = column()
                        .gap_0()
                        .min_w_0()
                        .flex_1()
                        .border_1()
                        .border_color(t.divider)
                        .child(
                            meta(t, format!("{}  {}", n + 1, label))
                                .text_color([t.subtle, t.git.outgoing, t.git.incoming][n])
                                .px(SM)
                                .py(XS)
                                .bg(t.panel),
                        )
                        .child(divider(t));
                    if let Some(bytes) = bytes {
                        if doc.editable() {
                            let count = doc.pane(n).map_or(0, |p| p.lines.len());
                            let doc = doc.clone();
                            let block = e.region;
                            let list =
                                uniform_list(("merge-source", n), count, move |rows, _, _| {
                                    rows.filter_map(|i| source_line(&doc, n, i, block, t))
                                        .collect()
                                })
                                .with_horizontal_sizing_behavior(
                                    ListHorizontalSizingBehavior::Unconstrained,
                                )
                                .track_scroll(&e.scroll[n])
                                .flex_1()
                                .min_h_0();
                            src = src.child(list)
                        } else {
                            src = src.child(meta(t, format!("{} bytes", bytes.len())).p(SM))
                        }
                        if let Some(stage) = &stages.0[n] {
                            src = src.child(
                                meta(t, format!("{:o}   {}", stage.mode, &stage.id[..10])).px(SM),
                            )
                        }
                    } else {
                        src = src.child(meta(t, "Absent").p(SM))
                    }
                    sources = sources.child(src)
                }
                body = body.child(sources);
                if doc.editable() {
                    if !doc.regions().is_empty() {
                        let mut choices = row().flex_wrap().child(meta(
                            t,
                            format!(
                                "Block {} / {} · {}",
                                e.region + 1,
                                doc.regions().len(),
                                if doc.regions()[e.region]
                                    .locate(buf.input.read(cx).value())
                                    .is_some()
                                {
                                    "Open"
                                } else {
                                    "Edited"
                                }
                            ),
                        ));
                        for (label, key) in [("Previous", "left"), ("Next", "right")] {
                            choices = choices.child(control(t, label, cx, move |s, w, cx| {
                                w.focus(&s.history.focus, cx);
                                s.resolve_key(key, w, cx);
                            }))
                        }
                        for (label, a) in [
                            ("Take 2", Choice::Current),
                            ("Take 3", Choice::Incoming),
                            ("Both · 2 then 3", Choice::Both),
                        ] {
                            choices = choices.child(
                                control(t, label, cx, move |s, w, cx| {
                                    s.resolution_choice(a, w, cx)
                                })
                                .text_color(t.accent),
                            )
                        }
                        body = body.child(choices)
                    }
                    let input = buf.input.clone();
                    let search = e.search.clone();
                    let mut local =
                        row()
                            .flex_wrap()
                            .child(control(t, "Check saved draft", cx, |s, _, cx| {
                                s.manage_draft(DraftAction::Read, cx)
                            }));
                    if let Some((draft, valid)) = &buf.saved {
                        let text = draft.text.clone();
                        if *valid {
                            let target = buf.input.clone();
                            local = local.child(control(
                                t,
                                "Restore in editor",
                                cx,
                                move |_, w, cx| {
                                    target.update(cx, |v, cx| v.set_value(&text, w, cx))
                                },
                            ));
                        } else {
                            local = local
                                .child(meta(t, "Stale · review only").text_color(t.warning))
                                .child(control(t, "Copy stale draft", cx, move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                                }));
                        }
                        local = local.child(control(t, "Delete draft…", cx, |s, _, _| {
                            if let Some(e) = &mut s.history.editor {
                                e.confirm = Some(Confirmation::DeleteDraft)
                            }
                        }));
                    }
                    if buf.dirty(cx) && buf.saved.as_ref().is_none_or(|(_, valid)| *valid) {
                        local = local.child(control(
                            t,
                            "Save local draft · plaintext",
                            cx,
                            |s, _, cx| s.manage_draft(DraftAction::Save, cx),
                        ))
                    }
                    body = body.child(local);
                    let mut result = row()
                        .flex_wrap()
                        .child(meta(
                            t,
                            if buf.dirty(cx) {
                                "RESULT · Unsaved"
                            } else {
                                "RESULT · Disk"
                            },
                        ))
                        .child(div().w(QUICK).child(search.clone()))
                        .child(control(t, "Find", cx, move |_, w, cx| {
                            let q = search.read(cx).value().to_owned();
                            input.update(cx, |v, cx| v.find(&q, w, cx));
                            w.focus(&input.focus_handle(cx), cx)
                        }));
                    for (label, redo) in [("Undo", false), ("Redo", true)] {
                        let input = buf.input.clone();
                        result = result.child(control(t, label, cx, move |_, w, cx| {
                            input.update(cx, |v, cx| v.undo(redo, w, cx))
                        }))
                    }
                    body = body
                        .child(divider(t))
                        .child(result)
                        .child(buf.input.clone());
                    if buf.input.read(cx).limited() {
                        body = body.child(
                            meta(
                                t,
                                "Edit rejected · use LF text under 64 KiB and 1,024 lines",
                            )
                            .text_color(t.warning),
                        )
                    }
                } else {
                    body = body.child("Binary or oversized text · whole file only")
                }
                let mut actions = row().flex_wrap();
                if doc.editable() && buf.dirty(cx) {
                    actions = actions.child(control(t, "Discard…", cx, |s, _, _| {
                        if let Some(e) = &mut s.history.editor {
                            e.confirm = Some(Confirmation::Discard)
                        }
                    }));
                    for (label, a) in [
                        ("Save result…", Write::Save),
                        ("Save and stage…", Write::SaveAndStage),
                    ] {
                        actions = actions.child(
                            control(t, label, cx, move |s, _, _| {
                                if let Some(e) = &mut s.history.editor {
                                    e.confirm = Some(Confirmation::File(Pick::Draft, a))
                                }
                            })
                            .text_color(t.accent),
                        )
                    }
                } else {
                    for (label, n) in [("Whole stage 2…", 1), ("Whole stage 3…", 2)] {
                        if doc.source(n).is_none() && doc.working().is_some() {
                            actions = actions.child(
                                control(t, "Delete and stage…", cx, move |s, _, _| {
                                    if let Some(e) = &mut s.history.editor {
                                        e.confirm = Some(Confirmation::File(
                                            Pick::Side(n),
                                            Write::SaveAndStage,
                                        ))
                                    }
                                })
                                .text_color(t.warning),
                            )
                        } else if doc.source(n).is_some() {
                            actions = actions.child(control(t, label, cx, move |s, _, _| {
                                if let Some(e) = &mut s.history.editor {
                                    e.confirm =
                                        Some(Confirmation::File(Pick::Side(n), Write::SaveAndStage))
                                }
                            }))
                        }
                    }
                    actions = actions.child(
                        control(t, "Stage disk result…", cx, |s, _, _| {
                            if let Some(e) = &mut s.history.editor {
                                e.confirm = Some(Confirmation::File(Pick::Disk, Write::Stage))
                            }
                        })
                        .text_color(t.accent),
                    )
                }
                body = body.child(actions)
            } else {
                for (i, stage) in stages.0.iter().enumerate() {
                    if let Some(v) = stage {
                        body = body.child(meta(
                            t,
                            format!("Stage {}   {:o}   {}", i + 1, v.mode, v.id),
                        ))
                    }
                }
            }
        }
        pane.child(
            row()
                .items_stretch()
                .gap_0()
                .min_h_0()
                .flex_1()
                .child(side)
                .child(body.id("resolution-pane").overflow_y_scroll()),
        )
    }
}

impl Shell {
    fn prepare_editor(&mut self, cx: &mut Context<Self>) {
        let h = &mut self.history;
        h.reset(cx);
        h.desk = None;
        h.active = true;
        h.drafts.retain(|v| v.dirty(cx));
        h.editor = Some(Editor {
            workspace: None,
            files: vec![],
            selected: 0,
            region: 0,
            scroll: Default::default(),
            buffer: None,
            confirm: None,
            message: cx.new(|cx| Input::new(Field::Multi, "Commit message", cx)),
            search: cx.new(|cx| Input::new(Field::Search, "Find in result", cx)),
        });
    }
    pub(super) fn manual_preview(
        &mut self,
        kind: conflict::Manual,
        id: String,
        cx: &mut Context<Self>,
    ) {
        if self.branches.writing || self.review.comparing() {
            return;
        }
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        self.prepare_editor(cx);
        self.history_job(
            cx,
            move |c| {
                let cat = Arc::new(Catalog::inspect(snap, &c)?);
                let plan = cat.manual(kind, &id, &c)?;
                Ok((cat, plan))
            },
            |s, (a, p), _| {
                if let Some(e) = &mut s.history.editor {
                    e.confirm = Some(Confirmation::Start(a, Box::new(p)))
                }
            },
        )
    }
}

fn reveal(e: &Editor, buf: &Buffer, w: &Window, cx: &mut Context<Shell>) {
    if let Some(block) = buf.doc.regions().get(e.region) {
        let mut line = None;
        for n in [1, 2] {
            if let Some(r) = &block.lines[n] {
                line = Some(r.start);
                e.scroll[n].scroll_to_item(r.start.saturating_sub(1), ScrollStrategy::Top)
            }
        }
        if let Some(i) = line {
            e.scroll[0].scroll_to_item(i.saturating_sub(1), ScrollStrategy::Top)
        }
        buf.input.update(cx, |v, cx| {
            if let Some(r) = block.locate(v.value()) {
                v.reveal(r.start, w, cx)
            }
        })
    }
}
pub(super) fn highlight_line(
    t: Theme,
    text: &str,
    range: &std::ops::Range<usize>,
    spans: &[flux_git::diff::syntax::Span],
) -> StyledText {
    let mut runs = vec![];
    let start = spans.partition_point(|s| s.range.end <= range.start);
    for span in &spans[start..] {
        if span.range.start >= range.end {
            break;
        }
        use flux_git::diff::syntax::Tone::*;
        let color = match span.tone {
            Keyword | Type => t.git.renamed,
            String => t.git.added,
            Number | Constant => t.git.modified,
            Comment => t.muted,
            Function => t.info,
            Property => t.accent,
        };
        runs.push((
            span.range.start.saturating_sub(range.start)
                ..span.range.end.min(range.end) - range.start,
            HighlightStyle {
                color: Some(color),
                ..Default::default()
            },
        ))
    }
    StyledText::new(text.to_owned()).with_highlights(runs)
}

fn source_line(doc: &Document, n: usize, i: usize, block: usize, t: Theme) -> Option<Div> {
    let pane = doc.pane(n)?;
    let range = pane.lines.get(i)?;
    let text = std::str::from_utf8(doc.source(n)?.get(range.clone())?).ok()?;
    let selected = doc
        .regions()
        .get(block)
        .and_then(|r| r.lines[n].as_ref())
        .is_some_and(|r| r.contains(&i));
    Some(
        row()
            .h(LINE)
            .when(selected, |el| {
                el.bg(if n == 1 {
                    t.git.removed_line
                } else {
                    t.git.added_line
                })
            })
            .child(meta(t, format!("{:>3}", i + 1)))
            .child(
                div()
                    .typeface(Type::Key)
                    .whitespace_nowrap()
                    .child(highlight_line(t, text, range, &pane.spans)),
            ),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolve {
    Next,
    Previous,
    NextBlock,
    PreviousBlock,
    First,
    Second,
    Both,
    Focus,
    Find,
    Save,
    Stage,
    Publish,
    Continue,
    Abort,
    Reload,
}
impl Shell {
    pub(crate) fn resolve_available(&self, a: Resolve) -> bool {
        use Resolve::*;
        let h = &self.history;
        let Some(e) = &h.editor else { return false };
        if h.busy
            || self.review.comparing()
            || self.branches.writing
            || self.lib.opening
            || e.confirm.is_some()
        {
            return false;
        }
        let op = e.workspace.as_ref().and_then(|w| w.operation());
        let lifecycle = matches!(
            op,
            Some(
                flux_git::Operation::Merge
                    | flux_git::Operation::Revert
                    | flux_git::Operation::CherryPick
            )
        );
        let buf = e.buffer.and_then(|i| h.drafts.get(i));
        match a {
            Next => e.selected + 1 < e.files.len(),
            Previous => e.selected > 0,
            Reload => true,
            Continue => lifecycle && e.files.is_empty(),
            Abort => lifecycle && !e.files.is_empty(),
            Stage => buf.is_some(),
            Focus | Find | Save | Publish => buf.is_some_and(|b| b.doc.editable()),
            _ => buf.is_some_and(|b| !b.doc.regions().is_empty()),
        }
    }
    pub(crate) fn resolve_action(&mut self, a: Resolve, w: &mut Window, cx: &mut Context<Self>) {
        use Resolve::*;
        if !self.resolve_available(a) {
            return;
        }
        let h = &mut self.history;
        let Some(e) = &mut h.editor else { return };
        match a {
            Next | Previous | NextBlock | PreviousBlock => {
                w.focus(&h.focus, cx);
                self.resolve_key(
                    match a {
                        Next => "down",
                        Previous => "up",
                        NextBlock => "right",
                        _ => "left",
                    },
                    w,
                    cx,
                );
            }
            Reload => self.open_conflicts(cx),
            Continue | Abort => self.finish_preview(
                if a == Continue {
                    Finish::Continue
                } else {
                    Finish::Abort
                },
                cx,
            ),
            Focus | Find => {
                if let Some(b) = e.buffer.and_then(|i| h.drafts.get(i)) {
                    let field = if a == Find { &e.search } else { &b.input };
                    w.focus(&field.focus_handle(cx), cx)
                }
            }
            First | Second | Both => self.resolution_choice(
                match a {
                    First => Choice::Current,
                    Second => Choice::Incoming,
                    _ => Choice::Both,
                },
                w,
                cx,
            ),
            Save | Publish | Stage => {
                if a == Stage
                    && e.buffer
                        .and_then(|i| h.drafts.get(i))
                        .is_some_and(|b| b.dirty(cx))
                {
                    h.error = Some("Save or discard the draft before staging disk content.")
                } else {
                    e.confirm = Some(match a {
                        Save => Confirmation::File(Pick::Draft, Write::Save),
                        Publish => Confirmation::File(Pick::Draft, Write::SaveAndStage),
                        _ => Confirmation::File(Pick::Disk, Write::Stage),
                    })
                }
            }
        }
        cx.notify()
    }
}
#[cfg(test)]
mod tests {
    use super::{Resolve, Shell, Theme};
    use crate::{Session, repository::support::Fixture};
    use gpui::TestAppContext;
    #[gpui::test]
    fn edit_and_reopen(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("one", "base\n");
        f.commit();
        f.git(&["checkout", "-qb", "other"]);
        f.write("one", "other\n");
        f.commit();
        f.git(&["checkout", "main"]);
        f.write("one", "main\n");
        f.commit();
        assert!(!f.run(&["merge", "other"]).status.success());
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("shift-f4");
        cx.run_until_parked();
        cx.update(|w, cx| {
            v.update(cx, |s, cx| {
                assert!(s.resolve_available(Resolve::Both));
                s.resolve_action(Resolve::Both, w, cx);
                let input = s.history.drafts[0].input.clone();
                assert_eq!(input.read(cx).value(), "main\nother\n");
                input.update(cx, |d, cx| {
                    d.undo(false, w, cx);
                    assert!(flux_git::conflict::markers(d.value()));
                    d.undo(true, w, cx);
                    assert_eq!(d.value(), "main\nother\n");
                    d.set_value("手動\n", w, cx)
                });
                s.history.leave(cx);
                s.open_conflicts(cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            v.update(cx, |s, cx| {
                assert_eq!(s.history.drafts.len(), 1);
                assert_eq!(s.history.drafts[0].input.read(cx).value(), "手動\n");
                assert!(s.history.warn_drafts(cx));
            })
        });
        assert!(!f.git(&["ls-files", "-u"]).is_empty());
    }
}
