use super::view::control;
use super::*;
use flux_git::mutation::{Direction, Effect, Failure, Files as FilePlan, Receipt};
use flux_git::mutation::{Lines as Marks, Partial};
use flux_git::{
    Snapshot,
    mutation::{CommitInfo, CommitPlan, Person, Undo as UndoPlan},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Restore,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Recover,
    Compose,
    Submit,
    Identity,
    SaveIdentity,
    Amend,
    Undo,
    ClearDraft,
    Remember,
    CloseComposer,
    StageHunk,
    UnstageHunk,
    StageLines,
    UnstageLines,
    Clear,
    Stage,
    Unstage,
    StageAll,
    UnstageAll,
    Confirm,
    CancelJob,
    Dismiss,
}
use self::Write::*;
enum Prepared {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Restore(flux_git::mutation::Restoration),
    Commit(Box<CommitPlan>, u64),
    Configure(Arc<Snapshot>, Person, Box<CommitInfo>),
    Undo(Arc<Snapshot>, UndoPlan),
    Partial(Partial),
    Files(FilePlan),
}
impl Prepared {
    fn execute(self, c: &Cancel) -> Receipt {
        match self {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Self::Restore(p) => p.execute(c),
            Self::Commit(p, _) => p.execute(c),
            Self::Configure(s, p, info) => info.configure(&s, p, c),
            Self::Undo(s, u) => u.execute(&s, c),
            Self::Partial(p) => p.execute(c),
            Self::Files(p) => p.execute(c),
        }
    }
}
struct Preview {
    label: String,
    plan: Prepared,
}
#[derive(Default)]
pub(super) struct Writes {
    pub(super) marks: Marks,
    pub(super) anchor: Option<(usize, usize)>,
    running: HashMap<PathBuf, Cancel>,
    preview: Option<Preview>,
    notice: Option<(bool, String)>,
}
impl Writes {
    pub(super) fn confirming(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn has_dialog(&self) -> bool {
        self.preview.is_some() || self.notice.is_some()
    }
}
impl Review {
    pub(super) fn partial_label(&self) -> Option<&'static str> {
        if self.comparing() {
            return None;
        }
        let d = self.cache.doc.as_ref()?;
        let l = self.cache.layout.as_ref()?;
        if self.running.is_some()
            || l.truncated
            || l.hunks.is_empty()
            || d.result.request.ignore_space
            || d.text()?.sources.iter().any(|s| s.lfs)
        {
            return None;
        }
        match self.tab.mode {
            Comparison::Staged => Some("Unstage"),
            Comparison::Unstaged => Some("Stage"),
            _ => None,
        }
    }
    pub(super) fn mark_line(&mut self, side: usize, i: usize, extend: bool) {
        self.cancel_preview();
        if extend
            && let Some((old, j)) = self.writes.anchor
            && old == side
            && let Some(l) = &self.cache.layout
        {
            for v in &l.rows {
                if let Row::Line(line) = v.row
                    && line.kind != diff::Kind::Context
                    && let Some(k) = line.number[side]
                    && (i.min(j)..=i.max(j)).contains(&k)
                {
                    self.writes.marks.insert((side, k));
                }
            }
        } else if !self.writes.marks.remove(&(side, i)) {
            self.writes.marks.insert((side, i));
        }
        self.writes.anchor = Some((side, i))
    }
    pub fn stop_writes(&self) {
        for token in self.writes.running.values() {
            token.cancel()
        }
    }
    pub fn writes_to(&self, path: &Path) -> bool {
        self.writes.running.contains_key(path)
    }
    pub fn writing(&self) -> bool {
        !self.writes.running.is_empty()
    }
    pub(super) fn cancel_preview(&mut self) {
        self.writes.preview = None;
    }
    pub(super) fn leave(&mut self) {
        self.writes.preview = None;
        self.writes.notice = None;
    }
    pub(super) fn can_write(&self, a: Write) -> bool {
        let supported = self.partial_label().is_some();
        match a {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Restore => {
                self.tab.mode == Comparison::Unstaged
                    && self.tab.marked.is_empty()
                    && self.cache.doc.as_ref().is_some_and(|d| {
                        !d.result.request.ignore_space
                            && d.text().is_some()
                            && matches!(d.result.files[0].mode, Some(0o100644 | 0o100755))
                            && matches!(d.result.changes[1], Change::Modified | Change::Deleted)
                    })
            }
            Submit => {
                self.tab.composing && self.tab.draft.as_ref().is_some_and(|d| d.info.is_some())
            }
            Amend => self
                .tab
                .draft
                .as_ref()
                .is_some_and(|d| d.info.as_ref().is_some_and(|i| i.can_amend())),
            Undo => self
                .tab
                .draft
                .as_ref()
                .is_some_and(|d| d.undo.is_some() && d.info.as_ref().is_some_and(|i| !i.shared)),
            StageHunk | StageLines => {
                supported
                    && self.tab.mode == Comparison::Unstaged
                    && (a == StageHunk || !self.writes.marks.is_empty())
            }
            UnstageHunk | UnstageLines => {
                supported
                    && self.tab.mode == Comparison::Staged
                    && (a == UnstageHunk || !self.writes.marks.is_empty())
            }
            Confirm => self.writes.confirming(),
            Stage | Unstage => self.tab.path.is_some() || !self.tab.marked.is_empty(),
            _ => true,
        }
    }
}
impl Shell {
    pub(super) fn write_issue(&mut self, e: Failure, cx: &mut Context<Self>) {
        self.review.writes.notice = Some((true, e.message().into()));
        cx.notify()
    }
    fn write_task(
        &mut self,
        job: impl FnOnce(&Cancel) -> Result<Preview, Failure> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        let key = snap.location.git_dir.clone();
        let generation = snap.generation;
        let selected = self.review.tab.path.clone();
        let cancel = Cancel::default();
        let state = &mut self.review.writes;
        state.notice = None;
        state.preview = None;
        state.running.insert(key.clone(), cancel.clone());
        let task = cx.background_spawn(async move { job(&cancel) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.review.writes.running.remove(&key);
                cx.notify();
                if !s
                    .repo
                    .current
                    .as_ref()
                    .is_some_and(|(_, snap)| snap.location.git_dir == key)
                {
                    return;
                }
                if s.repo.current.as_ref().is_some_and(|(_, snap)| {
                    snap.generation != generation || selected != s.review.tab.path
                }) {
                    return s.write_issue(Failure::Stale, cx);
                }
                match result {
                    Ok(p) => s.review.writes.preview = Some(p),
                    Err(e) => s.write_issue(e, cx),
                }
            });
        })
        .detach()
    }
    fn publish(&mut self, preview: Preview, cx: &mut Context<Self>) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        let key = snap.location.git_dir.clone();
        let name = display(&snap.location.name.to_string_lossy());
        let c = Cancel::default();
        self.review.writes.running.insert(key.clone(), c.clone());
        let revision = if let Prepared::Commit(_, rev) = &preview.plan {
            Some(*rev)
        } else {
            None
        };
        let tab_id = self.lib.data.active;
        if revision.is_some_and(|rev| {
            self.review
                .tab
                .draft
                .as_ref()
                .is_none_or(|d| d.revision != rev)
        }) {
            self.review.writes.running.remove(&key);
            return self.write_issue(Failure::Stale, cx);
        }
        let task = cx.background_spawn(async move { preview.plan.execute(&c) });
        cx.spawn(async move |weak, cx| {
            let receipt = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.review.writes.running.remove(&key);
                let failed = receipt.result.is_err();
                let active = s.review.active == tab_id;
                let tab = if active {
                    Some(&mut s.review.tab)
                } else {
                    tab_id.and_then(|id| s.review.tabs.get_mut(&id))
                };
                let mut cleared = false;
                if let Some(tab) = tab {
                    if matches!(receipt.result, Ok(Effect::Commit(_)))
                        && let Some(d) = tab.draft.as_mut()
                    {
                        if Some(d.revision) == revision {
                            cleared = true;
                            let mut draft = super::composer::Draft::new(cx);
                            draft.undo = receipt.undo;
                            tab.draft = Some(draft);
                            tab.composing = false;
                        } else {
                            d.amend = None;
                            d.undo = receipt.undo
                        }
                    }
                    if let Some(d) = tab.draft.as_mut() {
                        if matches!(receipt.result, Ok(Effect::Configured)) {
                            d.configuring = false;
                        }
                        if matches!(receipt.result, Ok(Effect::Undone(_))) {
                            d.undo = None;
                        }
                    }
                }
                if cleared {
                    s.save_message(&key, "", "", cx);
                }
                let label = match receipt.result {
                    Ok(Effect::Undone(id)) => {
                        format!("Returned to {:.10} · changes kept in index", id.0)
                    }
                    Err(e) => e.message().to_string(),
                    Ok(Effect::Index) => "Index updated".into(),
                    Ok(Effect::Commit(id)) => format!("Committed {}", id.0),
                    Ok(Effect::Configured) => "Repository identity saved".into(),
                    Ok(Effect::Restored) => "Restored from index".into(),
                    Ok(Effect::Recovered) => "Recovered file".into(),
                };
                let label = if receipt.cancellation_requested && !failed {
                    format!("{label} · cancellation arrived too late")
                } else {
                    label
                };
                if s.repo
                    .current
                    .as_ref()
                    .is_some_and(|(_, snap)| snap.location.git_dir == key)
                {
                    s.review.writes.notice = Some((failed, label));
                    s.review.tab.marked.clear();
                    s.review.clear(cx);
                    s.refresh(Refresh::Full, cx);
                } else {
                    s.lib.message = Some(format!("{name} · {label}"))
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub(super) fn write_action(&mut self, a: Write, _w: &mut Window, cx: &mut Context<Self>) {
        if self.review.comparing() {
            return;
        }
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        if a == Remember {
            self.lib.data.no_drafts ^= true;
            self.persist(cx);
            if let Some(d) = &self.review.tab.draft {
                let (subject, body) = d.message(cx);
                self.save_message(&snap.location.git_dir, &subject, &body, cx)
            }
            return;
        }
        if matches!(a, Compose | CloseComposer | Amend | Identity | ClearDraft) {
            return self.compose(a, _w, cx);
        }
        let r = &mut self.review;
        let state = &mut r.writes;
        if a == Dismiss {
            state.preview = None;
            state.notice = None;
            r.tab.marked.clear();
            return;
        }
        if let Some(c) = state.running.get(&snap.location.git_dir) {
            if a == CancelJob {
                c.cancel()
            }
            return;
        }
        if !self.repo.ready() {
            return self.write_issue(Failure::Busy, cx);
        }
        if a == Confirm {
            if let Some(p) = state.preview.take() {
                self.publish(p, cx)
            }
            return;
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if matches!(a, Restore | Recover) {
            let doc = r.cache.doc.clone();
            return self.write_task(
                move |c| {
                    use flux_git::mutation::Restoration;
                    let root = flux_core::Storage::discover()
                        .map_err(|_| Failure::Recovery)?
                        .recovery_dir();
                    let plan = if a == Restore {
                        Restoration::prepare(snap, &doc.ok_or(Failure::Selection)?.result, root, c)?
                    } else {
                        Restoration::recovery(snap, root, c)?
                    };
                    let label = if a == Restore {
                        "Replace working file from index? Replaces previous recovery copy."
                    } else {
                        "Restore previous bytes or absence? This consumes the recovery copy."
                    };
                    Ok(Preview {
                        label: format!("{} · {}", display(&plan.path().to_string_lossy()), label),
                        plan: Prepared::Restore(plan),
                    })
                },
                cx,
            );
        }
        if matches!(a, Submit | SaveIdentity | Undo) {
            let Some(d) = &r.tab.draft else { return };
            let preview = match a {
                SaveIdentity => {
                    let Some(info) = d.info.clone() else { return };
                    let p = d.person(cx);
                    if !p.valid() {
                        return self.write_issue(Failure::Identity, cx);
                    }
                    Preview {
                        label: "Change local user.name and user.email for this repository?".into(),
                        plan: Prepared::Configure(snap, p, Box::new(info)),
                    }
                }
                Undo => {
                    let Some(u) = d.undo.clone().filter(|u| u.matches(&snap)) else {
                        return self.write_issue(Failure::Stale, cx);
                    };
                    Preview {
                        label: "Move branch back one commit? Index and working files stay intact."
                            .into(),
                        plan: Prepared::Undo(snap, u),
                    }
                }
                _ => {
                    let Some(info) = d.info.clone() else { return };
                    if d.amend.as_ref().is_some_and(|h| *h != snap.metadata.head) {
                        return self.write_issue(Failure::Stale, cx);
                    }
                    let amend = d.amend.is_some();
                    let count = snap.status.as_ref().map_or(0, |s| s.summary.staged);
                    let plan = match CommitPlan::new(
                        snap,
                        info,
                        d.subject.read(cx).value(),
                        d.body.read(cx).value(),
                        amend,
                    ) {
                        Ok(p) => p,
                        Err(e) => return self.write_issue(e, cx),
                    };
                    Preview {
                        label: format!(
                            "{} · {count} staged · working edits excluded",
                            if amend {
                                "Replace HEAD"
                            } else {
                                "Commit index"
                            }
                        ),
                        plan: Prepared::Commit(Box::new(plan), d.revision),
                    }
                }
            };
            state.notice = None;
            state.preview = Some(preview);
            return;
        }
        if a == Clear {
            state.marks.clear();
            state.anchor = None;
            return;
        }
        if matches!(a, StageHunk | UnstageHunk | StageLines | UnstageLines) {
            if !r.can_write(a) {
                return self.write_issue(Failure::Selection, cx);
            }
            let (Some(doc), Some(layout)) = (r.cache.doc.clone(), r.cache.layout.as_ref()) else {
                return;
            };
            let mut lines = r.writes.marks.clone();
            if matches!(a, StageHunk | UnstageHunk) {
                lines.clear();
                let Some(&start) = layout.hunks.get(r.hunk) else {
                    return;
                };
                for v in layout.rows.iter().skip(start + 1) {
                    match v.row {
                        Row::Header(_) | Row::Gap { .. } => break,
                        Row::Line(l) => {
                            if l.kind != diff::Kind::Context {
                                for (k, i) in l.number.iter().enumerate() {
                                    if let Some(n) = i {
                                        lines.insert((k, *n));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let label = format!(
                "{} {} changed lines · {}",
                r.partial_label().unwrap_or_default(),
                lines.len(),
                display(&doc.result.request.path.to_string_lossy())
            );
            return self.write_task(
                move |c| {
                    Ok(Preview {
                        label,
                        plan: Prepared::Partial(Partial::prepare(snap, &doc.result, lines, c)?),
                    })
                },
                cx,
            );
        }
        let Some(files) = snap.status.as_ref().and_then(|s| s.files.as_ref()) else {
            return;
        };
        let all = matches!(a, StageAll | UnstageAll);
        let stage = matches!(a, Stage | StageAll);
        let direction = if stage {
            Direction::Stage
        } else {
            Direction::Unstage
        };
        let paths: Vec<_> = files
            .iter()
            .filter(|f| {
                let chosen = if all {
                    true
                } else if r.tab.marked.is_empty() {
                    r.tab.path.as_ref() == Some(&f.path)
                } else {
                    r.tab.marked.contains(&f.path)
                };
                chosen
                    && if stage {
                        !matches!(
                            f.worktree,
                            Change::Clean | Change::Ignored | Change::Conflict
                        )
                    } else {
                        !matches!(f.index, Change::Clean | Change::Conflict)
                    }
            })
            .map(|f| f.path.clone())
            .collect();
        if paths.is_empty() {
            return self.write_issue(Failure::Empty, cx);
        }
        let doc = r.cache.doc.clone();
        self.write_task(
            move |c| {
                let plan =
                    FilePlan::prepare(snap, direction, paths, doc.as_ref().map(|v| &v.result), c)?;
                let label = format!(
                    "{direction:?} {} · {}",
                    plan.paths().len(),
                    plan.paths()
                        .iter()
                        .take(5)
                        .map(|p| display(&p.to_string_lossy()))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                Ok(Preview {
                    label,
                    plan: Prepared::Files(plan),
                })
            },
            cx,
        )
    }
    pub(crate) fn write_bar(&self, t: Theme, status: &Status, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let state = &r.writes;
        let tab = &r.tab;
        let mut bar = row()
            .gap(XS)
            .flex_wrap()
            .flex_none()
            .px(SM)
            .py(XS)
            .bg(t.secondary)
            .typeface(Type::Meta);
        if let Some((_, snap)) = &self.repo.current {
            if let Some(c) = state.running.get(&snap.location.git_dir) {
                return bar
                    .child(spinner(t.accent, "mutation", cx.reduce_motion()))
                    .child(if c.check().is_err() {
                        "Waiting for a safe stop…"
                    } else {
                        "Checking repository…"
                    })
                    .child(control(t, "Cancel", WriteAction(CancelJob), false, cx));
            }
            if snap.metadata.operation.is_some() || status.summary.conflicts > 0 {
                return bar
                    .text_color(t.warning)
                    .child("Writes paused · finish the active Git operation outside Flux");
            }
        }
        if let Some(p) = &state.preview {
            return bar
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .id("operation-summary")
                        .tooltip(tooltip(t, p.label.clone()))
                        .child(p.label.clone()),
                )
                .child(
                    control(t, "Confirm", WriteAction(Confirm), true, cx)
                        .track_focus(&r.confirmation)
                        .tooltip(tooltip(t, "F12 while focused")),
                )
                .child(control(t, "Cancel", WriteAction(Dismiss), false, cx));
        }
        if let Some((err, msg)) = &state.notice {
            return bar
                .text_color(if *err { t.warning } else { t.accent })
                .child(div().flex_1().min_w_0().truncate().child(msg.clone()))
                .child(control(t, "Dismiss", WriteAction(Dismiss), false, cx));
        }
        let sum = status.summary;
        bar = bar
            .child(control(
                t,
                format!("Unstaged {}", sum.unstaged),
                Choose(2),
                tab.group == 2,
                cx,
            ))
            .child(control(
                t,
                format!("New {}", sum.untracked),
                Choose(3),
                tab.group == 3,
                cx,
            ))
            .child(control(
                t,
                format!("Staged {}", sum.staged),
                Choose(1),
                tab.group == 1,
                cx,
            ))
            .child(spacer());
        if !state.marks.is_empty()
            && let Some(label) = r.partial_label()
        {
            bar = bar
                .child(control(
                    t,
                    format!("{label} {} lines", state.marks.len()),
                    WriteAction(if label == "Stage" {
                        StageLines
                    } else {
                        UnstageLines
                    }),
                    true,
                    cx,
                ))
                .child(control(t, "Clear", WriteAction(Clear), false, cx));
            return bar;
        }
        if !tab.marked.is_empty() {
            bar = bar.child(control(
                t,
                format!("{} selected ×", tab.marked.len()),
                WriteAction(Dismiss),
                true,
                cx,
            ))
        }
        if !tab.composing && sum.unstaged + sum.untracked > 0 {
            bar = bar
                .child(control(t, "+ Stage", WriteAction(Stage), false, cx))
                .child(control(t, "Stage all", WriteAction(StageAll), false, cx))
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if !tab.composing && r.can_write(Restore) {
            bar = bar.child(
                control(t, "Restore…", WriteAction(Restore), false, cx).text_color(t.warning),
            )
        }
        if !tab.composing && sum.staged > 0 {
            bar = bar
                .child(control(t, "− Unstage", WriteAction(Unstage), false, cx))
                .child(control(
                    t,
                    "Unstage all",
                    WriteAction(UnstageAll),
                    false,
                    cx,
                ))
        }
        bar.when(!tab.composing, |e| {
            e.child(control(t, "Commit…", WriteAction(Compose), true, cx))
        })
    }
}
use super::Action::Mutate as WriteAction;
