//! One account-scoped, replaceable page. Never retain signed URLs or log contents in history.
use super::pulls::field;
use super::*;
use flux_auth::{
    delivery::{Choice, Draft, Page as Snapshot, Route, Task as Job},
    pulls::{Project, clean},
};
use std::sync::Arc;
pub(super) struct Board {
    project: Project,
    location: Option<(Route, u16)>,
    back: Vec<(Route, u16)>,
    page: Option<Snapshot>,
    filter: Entity<Input>,
    title: Entity<Input>,
    tag: Entity<Input>,
    notes: Entity<Input>,
    editor: Option<Draft>,
    hits: Option<Arc<Vec<usize>>>,
    revision: u64,
    delete: bool,
}
impl Board {
    fn new(project: Project, cx: &mut Context<Shell>) -> Self {
        Self {
            project,
            location: None,
            back: vec![],
            page: None,
            filter: field(cx, Field::Search, "Filter this page"),
            title: field(cx, Field::Single, "Release title"),
            tag: field(cx, Field::Single, "Existing hosted tag"),
            notes: field(cx, Field::Multi, "Release notes · Markdown"),
            editor: None,
            hits: None,
            revision: 0,
            delete: false,
        }
    }
    fn draft(&self, cx: &App) -> Option<Draft> {
        let mut d = self.editor.clone()?;
        d.title = self.title.read(cx).value().into();
        d.tag = self.tag.read(cx).value().into();
        d.notes = self.notes.read(cx).value().into();
        Some(d)
    }
}
fn note(t: Theme, value: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(value.into())
}
fn button_for(
    t: Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Shell>,
    f: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Stateful<Div> {
    action(
        t,
        id,
        cx.listener(move |s, _, w, cx| {
            f(s, w, cx);
            cx.notify()
        }),
    )
    .child(label.into())
}
fn request(
    t: Theme,
    id: &'static str,
    label: &'static str,
    cx: &Context<Shell>,
    job: Job,
) -> Stateful<Div> {
    button_for(t, id, label, cx, move |s, w, cx| {
        s.delivery_job(job.clone(), true, w, cx)
    })
}
fn tabs() -> [(&'static str, Route); 6] {
    [
        ("Runs", Route::Runs(None, None)),
        ("Workflows", Route::Workflows),
        ("Deployments", Route::Deployments),
        ("Releases", Route::Releases),
        ("Local draft", Route::Local),
        ("Settings", Route::Settings),
    ]
}
impl Shell {
    pub(super) fn delivery_links(&self, t: Theme, p: Project, cx: &Context<Self>) -> Div {
        let mut bar = row().gap(SM).flex_wrap();
        for (name, r) in [
            ("Actions", Route::Runs(None, None)),
            ("Releases", Route::Releases),
            ("Repository settings", Route::Settings),
        ] {
            let project = p.clone();
            bar = bar.child(button_for(t, name, name, cx, move |s, w, cx| {
                s.open_delivery(project.clone(), r.clone(), w, cx)
            }))
        }
        bar
    }
    pub(super) fn open_delivery(
        &mut self,
        p: Project,
        r: Route,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.account_page(Page::Delivery, w, cx);
        self.accounts.delivery = Some(Board::new(p, cx));
        self.delivery_job(Job::Browse(r, 1), false, w, cx)
    }
    pub(crate) fn delivery_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let a = &self.accounts;
        let Some(b) = &a.delivery else { return false };
        if key == "escape" && !a.focus.is_focused(w) {
            w.focus(&a.focus, cx);
            return true;
        }
        if a.job.is_some() || !a.focus.is_focused(w) || b.editor.is_some() {
            return false;
        }
        if key == "/"
            && b.page
                .as_ref()
                .is_some_and(|p| !p.rows.is_empty() || p.logs.is_some())
        {
            w.focus(&b.filter.focus_handle(cx), cx);
            return true;
        }
        if key == "r"
            && let Some((r, n)) = &b.location
        {
            self.delivery_job(Job::Browse(r.clone(), *n), false, w, cx);
            return true;
        }
        false
    }
    fn delivery_job(&mut self, job: Job, push: bool, w: &mut Window, cx: &mut Context<Self>) {
        let a = &mut self.accounts;
        let Some(b) = &a.delivery else { return };
        if a.job.is_some() {
            return;
        }
        w.focus(&a.focus, cx);
        let p = b.project.clone();
        let location = match &job {
            Job::Browse(r, n) => Some((r.clone(), *n)),
            Job::Save(..) | Job::Delete(_) => Some((Route::Local, 1)),
            _ => None,
        };
        let generating = matches!(job, Job::Generate(_));
        let committing = matches!(job, Job::Commit(_));
        a.error = None;
        a.notice = None;
        a.generation += 1;
        let generation = a.generation;
        let c = Cancel::default();
        a.job = Some(c.clone());
        let task = cx.background_spawn(async move {
            let storage = flux_core::Storage::discover().map_err(|_| flux_auth::Error::Metadata)?;
            Service::new(storage.accounts_path()).deliver(&p, job, &c)
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update_in(cx, |s, w, cx| {
                let a = &mut s.accounts;
                if a.generation != generation {
                    return;
                }
                let Some(b) = a.delivery.as_mut() else { return };
                a.job = None;
                match result {
                    Err(e) => {
                        a.error = Some(e);
                        if committing {
                            b.page = None;
                        }
                    }
                    Ok(page) if generating=>{
                        if b.notes.read(cx).value().is_empty(){
                            b.notes.update(cx,|v,cx|v.set_value(&page.description,w,cx));
                            a.notice=Some("GitHub generated these notes. Review and edit them before submission.");
                        }
                    }
                    Ok(page) => {
                        if push && let Some(old) = b.location.take() {
                            if b.back.len() >= 16 {
                                b.back.remove(0);
                            }
                            b.back.push(old)
                        }
                        if matches!(location, Some((Route::Local, _))) {
                            b.revision = page.revision
                        }
                        b.location = location;
                        b.filter.update(cx, |v, cx| v.clear(w, cx));
                        b.hits = None;
                        b.delete = false;
                        if page.confirm.is_none() {
                            b.editor = None
                        }
                        b.page = Some(page)
                    }
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn matches_delivery(&self, p: &Project) -> bool {
        self.repo.current.is_some()
            && !self.lib.opening
            && !self.review.comparing()
            && self
                .lib
                .data
                .active
                .and_then(|id| self.lib.data.entries.get(&id))
                .is_some_and(|e| {
                    e.hosted
                        .values()
                        .any(|key| *key == (p.account, p.repository))
                })
    }
    fn delivery_choice(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = self.accounts.delivery.as_mut() else {
            return;
        };
        match choice {
            Choice::Visit(r) => self.delivery_job(Job::Browse(r, 1), true, w, cx),
            Choice::Web(url) => cx.open_url(&url),
            Choice::History(id) => {
                let project = b.project.clone();
                if self.matches_delivery(&project) {
                    self.dismiss(w, cx);
                    self.run_history(id, w, cx)
                }
            }
            Choice::Edit(d) => {
                b.title.update(cx, |v, cx| v.set_value(&d.title, w, cx));
                b.tag.update(cx, |v, cx| v.set_value(&d.tag, w, cx));
                b.notes.update(cx, |v, cx| v.set_value(&d.notes, w, cx));
                w.focus(&b.title.focus_handle(cx), cx);
                b.editor = Some(d)
            }
            Choice::Download(_) | Choice::Upload(_) => {
                let upload = matches!(choice, Choice::Upload(_));
                let picker = cx.prompt_for_paths(PathPromptOptions {
                    files: upload,
                    directories: !upload,
                    multiple: false,
                    prompt: Some(
                        if upload {
                            "Review file"
                        } else {
                            "Save download here"
                        }
                        .into(),
                    ),
                });
                let generation = self.accounts.generation;
                cx.spawn(async move |weak, cx| {
                    let Ok(Ok(Some(mut paths))) = picker.await else {
                        return;
                    };
                    let Some(path) = paths.pop() else { return };
                    let job = match choice {
                        Choice::Download(f) => Job::Download(f, path),
                        Choice::Upload(id) => Job::Upload(id, path),
                        _ => return,
                    };
                    let _ = weak.update_in(cx, |s, w, cx| {
                        if s.accounts.generation == generation {
                            s.delivery_job(job, true, w, cx)
                        }
                    });
                })
                .detach()
            }
            other => self.delivery_job(Job::Review(other), true, w, cx),
        }
    }
    fn filter_log(&mut self, cx: &mut Context<Self>) {
        let a = &mut self.accounts;
        let Some(b) = &a.delivery else { return };
        let Some(lines) = b.page.as_ref().and_then(|p| p.logs.clone()) else {
            return;
        };
        let term = b.filter.read(cx).value().to_lowercase();
        let c = Cancel::default();
        a.job = Some(c.clone());
        a.generation += 1;
        let generation = a.generation;
        let job = cx.background_spawn(async move {
            let hits = lines
                .iter()
                .enumerate()
                .take_while(|_| c.check().is_ok())
                .filter_map(|(i, s)| s.to_lowercase().contains(&term).then_some(i))
                .collect::<Vec<_>>();
            Arc::new(hits)
        });
        cx.spawn(async move |weak, cx| {
            let hits = job.await;
            let _ = weak.update(cx, |s, cx| {
                let a = &mut s.accounts;
                if a.generation == generation
                    && let Some(b) = &mut a.delivery
                {
                    b.hits = Some(hits);
                    a.job = None;
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub(super) fn delivery_dialog(
        &self,
        b: &Board,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let a = &self.accounts;
        let busy = a.job.is_some();
        let mut panel = dialog(t, "GitHub delivery")
            .track_focus(&a.focus)
            .w(relative(0.86))
            .max_h(relative(0.9))
            .gap(SM)
            .child(
                row()
                    .gap(SM)
                    .child(Icon::Repository.draw(t.accent))
                    .child(div().truncate().flex_1().child(format!(
                        "{}   ·   {}   ·   ID {}",
                        b.project.name,
                        a.login(b.project.account),
                        b.project.repository
                    )))
                    .child(button_for(
                        t,
                        "done",
                        if busy { "Cancel" } else { "Done" },
                        cx,
                        |s, w, cx| s.dismiss(w, cx),
                    )),
            )
            .child(divider(t));
        if let Some(e) = a.error {
            panel = panel.child(div().text_color(t.error).child(e.message()))
        }
        if busy {
            return panel
                .child("Working… Closing stops local work. Sent requests can still take effect.");
        }
        let mut bar = row().gap(XS).flex_wrap();
        if !b.back.is_empty() {
            bar = bar.child(button_for(t, "back", "‹ Back", cx, |s, w, cx| {
                if let Some((r, n)) = s.accounts.delivery.as_mut().and_then(|b| b.back.pop()) {
                    s.delivery_job(Job::Browse(r, n), false, w, cx)
                }
            }))
        }
        if !b.project.name.is_empty() {
            for (name, r) in tabs() {
                bar = bar.child(request(t, name, name, cx, Job::Browse(r, 1)))
            }
        }
        if let Some((r, n)) = &b.location {
            bar = bar.child(request(
                t,
                "refresh",
                "Refresh",
                cx,
                Job::Browse(r.clone(), *n),
            ))
        }
        let confirm = b.page.as_ref().and_then(|p| p.confirm.clone());
        if confirm.is_none()
            && let Some(d) = b.draft(cx)
        {
            let mut editor = column().gap(SM).child(header(t, "Release draft"));
            if d.editing() {
                editor = editor.child(format!("Hosted tag · {}", clean(&d.tag, 128)))
            } else {
                editor = editor.child(b.tag.clone())
            }
            let state = if d.prerelease {
                "✓ Prerelease"
            } else {
                "Standard release"
            };
            let toggle = button_for(t, "pre", state, cx, |s, _, _| {
                if let Some(d) = s.accounts.delivery.as_mut().and_then(|b| b.editor.as_mut()) {
                    d.prerelease = !d.prerelease;
                }
            });
            editor=editor.child(b.title.clone()).child(b.notes.clone()).child(toggle)
                .child(note(t,"Save explicitly before leaving. Local drafts are plaintext. Review sends no release changes."));
            if let Some(notice) = a.notice {
                editor = editor.child(note(t, notice))
            }
            let mut tools = row()
                .flex_wrap()
                .gap(SM)
                .child(button_for(t, "exit", "Discard edits", cx, |s, _, _| {
                    if let Some(b) = &mut s.accounts.delivery {
                        b.editor = None
                    }
                }))
                .child(request(
                    t,
                    "save",
                    "Save locally",
                    cx,
                    Job::Save(d.clone(), b.revision),
                ));
            if !b.project.name.is_empty() {
                if !d.tag.is_empty() && d.notes.is_empty() {
                    tools = tools.child(request(
                        t,
                        "generate",
                        "Generate notes on GitHub",
                        cx,
                        Job::Generate(d.tag.clone()),
                    ));
                }
                tools = tools.child(request(
                    t,
                    "review",
                    "Review hosted draft…",
                    cx,
                    Job::Prepare(d),
                ))
            }
            return panel.child(editor.child(tools));
        }
        if confirm.is_none() {
            panel = panel.child(bar).child(divider(t))
        }
        let Some(page) = &b.page else { return panel };
        panel = panel.child(div().typeface(Type::Heading).child(clean(&page.title, 200)));
        let mut body = column()
            .gap(SM)
            .child(div().child(clean(&page.description, 34000)));
        let mut footer = None;
        if let Some(plan) = confirm {
            footer = Some(
                row()
                    .gap(SM)
                    .child(button_for(t, "cancel", "Cancel review", cx, |s, w, cx| {
                        if let Some(b) = &mut s.accounts.delivery {
                            if b.editor.is_some() {
                                b.page = None;
                                return;
                            }
                            if let Some((r, n)) = b.back.pop() {
                                s.delivery_job(Job::Browse(r, n), false, w, cx)
                            }
                        }
                    }))
                    .child(request(
                        t,
                        "submit",
                        "Confirm on GitHub",
                        cx,
                        Job::Commit(plan),
                    )),
            );
        } else if let Some(lines) = &page.logs {
            let lines = lines.clone();
            let hits = b.hits.clone();
            let len = hits.as_ref().map_or(lines.len(), |h| h.len());
            panel = panel.child(note(t, clean(&page.description, 255))).child(
                row()
                    .gap(SM)
                    .child(div().flex_1().child(b.filter.clone()))
                    .child(button_for(t, "find", "Find lines", cx, |s, _, cx| {
                        s.filter_log(cx)
                    }))
                    .child(note(t, format!("{len} lines"))),
            );
            return panel.child(
                uniform_list("job-lines", len, move |range, _, _| {
                    range
                        .map(|index| {
                            let i = hits.as_ref().map_or(index, |h| h[index]);
                            let line = &lines[i];
                            let color = if line.contains("##[error]") {
                                t.error
                            } else if line.contains("##[warning]") {
                                t.warning
                            } else {
                                t.subtle
                            };
                            row()
                                .h(LINE)
                                .gap(SM)
                                .typeface(Type::Code)
                                .child(div().w(px(GUTTER)).child((i + 1).to_string()))
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .text_color(color)
                                        .child(line.clone()),
                                )
                        })
                        .collect()
                })
                .h(QUICK),
            );
        } else if !page.rows.is_empty() {
            panel = panel.child(b.filter.clone())
        }
        let term = b.filter.read(cx).value().to_lowercase();
        for (i, r) in page.rows.iter().enumerate() {
            if !term.is_empty()
                && !r.title.to_lowercase().contains(&term)
                && !r.detail.to_lowercase().contains(&term)
            {
                continue;
            }
            let color = match r.title.split_whitespace().next() {
                Some("failure" | "timed_out") => t.error,
                Some("success") => t.success,
                Some("in_progress" | "queued") => t.info,
                Some("cancelled") => t.warning,
                _ => t.text,
            };
            let mut content = column()
                .gap(XS)
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_color(color)
                        .child(r.title.replace("in_progress   ·", "Running   ·")),
                )
                .child(note(t, r.detail.clone()).truncate());
            if let Some(choice) = &r.choice {
                if matches!(choice, Choice::History(_)) && !self.matches_delivery(&b.project) {
                    continue;
                }
                let choice = choice.clone();
                content = content.child(divider(t));
                body = body.child(
                    action(
                        t,
                        ("delivery", i),
                        cx.listener(move |s, _, w, cx| {
                            s.delivery_choice(choice.clone(), w, cx);
                            cx.notify()
                        }),
                    )
                    .w_full()
                    .h(BAR + SM)
                    .gap(SM)
                    .child(content)
                    .child("›"),
                )
            } else {
                body = body.child(content).child(divider(t))
            }
        }
        if page.draft.is_some() {
            body = body.child(if b.delete {
                request(
                    t,
                    "remove",
                    "Confirm local deletion",
                    cx,
                    Job::Delete(b.revision),
                )
            } else {
                button_for(t, "remove", "Delete local draft…", cx, |s, _, _| {
                    if let Some(b) = &mut s.accounts.delivery {
                        b.delete = true
                    }
                })
            })
        }
        if let Some((r, n)) = &b.location {
            let mut nav = row().gap(SM);
            if *n > 1 {
                nav = nav.child(request(
                    t,
                    "previous",
                    "Previous",
                    cx,
                    Job::Browse(r.clone(), n - 1),
                ))
            }
            if page.next && *n < u16::MAX {
                nav = nav.child(request(
                    t,
                    "next",
                    "Next",
                    cx,
                    Job::Browse(r.clone(), n + 1),
                ))
            }
            body = body.child(nav)
        }
        if let Some(actions) = footer {
            body = body.child(actions)
        }
        panel.child(scroll("delivery-body").flex_initial().child(body))
    }
}
#[cfg(test)]
mod tests {
    use super::{Board, Overlay, Page, Project, Route, Shell, Snapshot, Theme};
    use gpui::{Focusable, TestAppContext};
    #[gpui::test]
    fn log_focus_and_dismiss(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(crate::Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.update(|w, cx| {
            shell.update(cx, |s, cx| {
                s.open(Overlay::Accounts, w, cx);
                s.account_page(Page::Delivery, w, cx);
                let mut b = Board::new(
                    Project {
                        account: 7,
                        repository: 9,
                        name: "demo/atlas".into(),
                    },
                    cx,
                );
                b.location = Some((Route::Workflows, 1));
                b.page = Some(Snapshot {
                    title: "Job".into(),
                    description: "".into(),
                    rows: vec![],
                    next: false,
                    logs: Some(std::sync::Arc::new(vec!["test".into()])),
                    confirm: None,
                    draft: None,
                    revision: 0,
                });
                s.accounts.delivery = Some(b);
                assert!(s.delivery_key("/", w, cx));
                assert!(
                    s.accounts
                        .delivery
                        .as_ref()
                        .unwrap()
                        .filter
                        .focus_handle(cx)
                        .is_focused(w)
                );
                assert!(s.delivery_key("escape", w, cx));
            })
        });
        cx.simulate_keystrokes("escape");
        cx.update(|_, cx| assert!(shell.read(cx).accounts.delivery.is_none()))
    }
}
