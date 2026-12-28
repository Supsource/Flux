//! Desktop ownership of a single repository and a bounded refresh queue.
use crate::shell::Shell;
use flux_git::{Cancel, Error, Monitor, Options, Refresh, Repository, Snapshot};
#[cfg(not(feature = "gallery"))]
use flux_git::{Change, Head, Kind};
#[cfg(not(feature = "gallery"))]
use flux_ui::*;
use gpui::{prelude::*, *};
use std::{path::PathBuf, sync::Arc, time::Duration};

#[derive(Default)]
pub(crate) struct Workspace {
    path: Option<PathBuf>,
    session: usize,
    generation: u64,
    running: Option<Cancel>,
    pending: Option<Refresh>,
    current: Option<(Arc<Repository>, Arc<Snapshot>)>,
    monitor: Option<Monitor>,
    polling: Option<Task<()>>,
    error: Option<Error>,
    watch_failed: bool,
}

struct Inspection {
    repo: Arc<Repository>,
    snapshot: Arc<Snapshot>,
    monitor: Option<Monitor>,
}

impl Workspace {
    #[cfg(not(feature = "gallery"))]
    pub fn failed(&self) -> bool {
        self.error.is_some()
    }
    pub fn ready(&self) -> bool {
        self.current.is_some() && self.running.is_none()
    }
    pub fn active(&self) -> bool {
        self.path.is_some()
    }
    fn accepts(&self, generation: u64) -> bool {
        self.generation == generation && self.active()
    }
    pub(crate) fn stop(&mut self, cx: &App) {
        self.session += 1;
        self.generation += 1;
        if let Some(c) = &self.running {
            c.cancel()
        }
        self.pending = None;
        self.path = None;
        self.error = None;
        self.watch_failed = false;
        self.polling = None;
        let old = (self.monitor.take(), self.current.take());
        cx.background_spawn(async move { drop(old) }).detach();
    }
}

impl Shell {
    pub(crate) fn choose_repository(&self, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Repository".into()),
        });
        cx.spawn(async move |weak, cx| {
            let choice = selection.await;
            let _ = weak.update(cx, |s, cx| match choice {
                Ok(Ok(Some(mut paths))) => {
                    if let Some(path) = paths.pop() {
                        s.open_repository(path, cx)
                    }
                }
                Ok(Ok(None)) => (),
                _ => {
                    s.repo.error = Some(Error::Internal);
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub(crate) fn close_repository(&mut self, cx: &mut Context<Self>) {
        self.repo.stop(cx);
        cx.notify()
    }
    pub(crate) fn open_repository(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.repo.stop(cx);
        self.repo.path = Some(path);
        self.refresh(Refresh::Full, cx)
    }
    pub(crate) fn refresh(&mut self, scope: Refresh, cx: &mut Context<Self>) {
        let state = &mut self.repo;
        let Some(path) = state.path.clone() else {
            return;
        };
        if state.running.is_some() {
            if state.pending != Some(Refresh::Full) {
                state.pending = Some(scope)
            }
            return;
        }
        state.generation += 1;
        let generation = state.generation;
        let cancel = Cancel::default();
        state.running = Some(cancel.clone());
        let prior = state.current.clone();
        let watching = state.monitor.is_some();
        tracing::debug!(generation, ?scope, "starting inspection");
        state.error = None;
        let task = cx.background_spawn(async move {
            let repo = match &prior {
                Some((repo, _)) if scope == Refresh::Files => repo.clone(),
                _ => Arc::new(Repository::open(&path, &cancel)?),
            };
            // Losing the selected .git marker must never move the window to a parent repository.
            if prior
                .as_ref()
                .is_some_and(|(old, _)| old.location() != repo.location())
            {
                return Err(Error::Changed);
            }
            let monitor = if !watching {
                Monitor::start(repo.location()).ok()
            } else {
                None
            };
            cancel.check()?;
            let snapshot = match prior {
                Some((_, last)) if scope == Refresh::Files => {
                    repo.refresh_files(&last, generation, Options::default(), &cancel)?
                }
                _ => repo.snapshot(generation, Options::default(), &cancel)?,
            };
            cancel.check()?;
            Ok::<_, Error>(Inspection {
                repo,
                snapshot: Arc::new(snapshot),
                monitor,
            })
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.finish(generation, scope == Refresh::Files, result, cx)
            });
        })
        .detach();
        cx.notify()
    }
    fn finish(
        &mut self,
        generation: u64,
        files_only: bool,
        result: Result<Inspection, Error>,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.repo;
        state.running = None;
        if !state.accepts(generation) {
            cx.background_spawn(async move { drop(result) }).detach()
        } else {
            match result {
                Ok(Inspection {
                    repo,
                    snapshot,
                    monitor,
                }) => {
                    tracing::debug!(generation, "inspection complete");
                    state.path = Some(repo.location().root.clone());
                    if let Some(old) = state.current.replace((repo, snapshot)) {
                        cx.background_spawn(async move { drop(old) }).detach();
                    }
                    if monitor.is_some() {
                        state.monitor = monitor
                    }
                    state.watch_failed = state.monitor.is_none();
                    if state.monitor.is_some() && state.polling.is_none() {
                        state.polling = Some(cx.spawn(async move |weak, cx| {
                            loop {
                                cx.background_executor()
                                    .timer(Duration::from_millis(100))
                                    .await;
                                if weak
                                    .update(cx, |s, cx| {
                                        if let Some(scope) =
                                            s.repo.monitor.as_mut().and_then(Monitor::poll)
                                        {
                                            if scope == Refresh::Unavailable {
                                                s.repo.watch_failed = true;
                                                let old = s.repo.monitor.take();
                                                cx.background_spawn(async move { drop(old) })
                                                    .detach();
                                                cx.notify();
                                            } else {
                                                s.refresh(scope, cx)
                                            }
                                        }
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }));
                    }
                }
                Err(e) => {
                    tracing::warn!(?e, generation, "repository inspection failed");
                    state.error = Some(e);
                    if e == Error::Changed && files_only {
                        // A file event can race a checkout. Reopen once to reconcile metadata.
                        state.pending = Some(Refresh::Full);
                    }
                }
            }
        }
        if let Some(scope) = state.pending.take() {
            self.refresh(scope, cx)
        }
        cx.notify();
    }
}
#[cfg(not(feature = "gallery"))]
impl Shell {
    pub(crate) fn sidebar(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let name = self
            .repo
            .current
            .as_ref()
            .map(|(_, snap)| display(&snap.location.name.to_string_lossy()));
        div()
            .child(
                panel_header(t, "Repositories")
                    .child(spacer())
                    .child(icon_button(
                        t,
                        Icon::Folder,
                        "Open repository",
                        cx.listener(|s, _, _, cx| s.choose_repository(cx)),
                    )),
            )
            .child(
                row()
                    .mx(SM)
                    .px(SM)
                    .rounded(RADIUS)
                    .h(ROW)
                    .typeface(Type::Meta)
                    .text_color(t.muted)
                    .when(name.is_some(), |el| el.bg(t.selected).text_color(t.accent))
                    .child(Icon::Repository.draw(if name.is_some() { t.accent } else { t.muted }))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(name.unwrap_or_else(|| "No repositories".into())),
                    ),
            )
    }
    pub(crate) fn repository_view(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let state = &self.repo;
        let close = icon_button(
            t,
            Icon::Close,
            "Close repository",
            cx.listener(|s, _, _, cx| s.close_repository(cx)),
        );
        let refresh = icon_button(
            t,
            Icon::Fetch,
            "Refresh repository",
            cx.listener(|s, _, _, cx| s.refresh(Refresh::Full, cx)),
        );
        let mut pane = column().flex_1().min_w_0().gap_0();
        if let Some(error) = state.error {
            return pane
                .items_center()
                .justify_center()
                .gap(LG)
                .px(LG)
                .child(Icon::Error.draw(t.error).size(ROW))
                .child(empty(
                    t,
                    if state.current.is_some() {
                        "Refresh failed"
                    } else {
                        "Could not open repository"
                    },
                    error.message(),
                ))
                .child(
                    row()
                        .child(
                            button(
                                t,
                                "choose-again",
                                Variant::Primary,
                                State::Enabled,
                                cx.listener(|s, _, _, cx| s.choose_repository(cx)),
                            )
                            .aria_label("Choose another folder")
                            .child("Choose another folder"),
                        )
                        .child(refresh)
                        .child(close),
                );
        }
        let Some((_, snapshot)) = &state.current else {
            return pane
                .items_center()
                .justify_center()
                .gap(LG)
                .child(spinner(t.accent, "opening", cx.reduce_motion()))
                .child("Inspecting repository…")
                .child(
                    action(
                        t,
                        "cancel-open",
                        cx.listener(|s, _, _, cx| s.close_repository(cx)),
                    )
                    .aria_label("Cancel")
                    .child("Cancel"),
                );
        };
        let snap = snapshot.clone();
        let meta = &snap.metadata;
        let head = match &meta.head {
            Head::Detached(_) => "Detached HEAD".to_owned(),
            Head::Unborn(b) | Head::Attached(b, _) => display(&String::from_utf8_lossy(&b.0)),
        };
        let title = display(&snap.location.name.to_string_lossy());
        pane = pane
            .child(
                row()
                    .h(BAR)
                    .flex_none()
                    .px(LG)
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .typeface(Type::Heading)
                            .child(title),
                    )
                    .when(state.running.is_some(), |e| {
                        e.child(spinner(t.muted, "refresh", cx.reduce_motion()))
                    })
                    .child(refresh)
                    .child(close),
            )
            .child(
                row()
                    .px(LG)
                    .pb(MD)
                    .flex_wrap()
                    .child(Icon::Branch.draw(t.accent))
                    .child(div().truncate().text_color(t.accent).child(head))
                    .when(snap.location.kind != Kind::WorkingTree, |el| {
                        el.child(badge(t, format!("{:?}", snap.location.kind)))
                    })
                    .when_some(meta.operation, |el, op| {
                        el.child(badge(t, format!("{op:?} in progress")))
                    }),
            )
            .child(
                row()
                    .px(LG)
                    .pb(LG)
                    .text_color(t.muted)
                    .child(Icon::Commit.draw(t.muted))
                    .when_else(
                        meta.head.commit().is_some(),
                        |el| {
                            let Some(commit) = meta.head.commit() else {
                                return el;
                            };
                            el.child(
                                div()
                                    .typeface(Type::Key)
                                    .child(commit.id.0.chars().take(10).collect::<String>()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(display(&String::from_utf8_lossy(&commit.summary))),
                            )
                        },
                        |el| el.child("No commits yet"),
                    ),
            )
            .when(state.watch_failed, |el| {
                el.child(
                    message(Icon::Warning, t.warning, Error::Watcher.message())
                        .px(LG)
                        .pb(SM),
                )
            })
            .child(divider(t));
        let Some(status) = &snap.status else {
            return pane.child(centered(t, "Bare repository", "There is no working tree."));
        };
        let sum = status.summary;
        if sum.clean() {
            return pane.child(centered(
                t,
                "Working tree clean",
                "No staged or unstaged changes.",
            ));
        }
        let count = status.files.as_ref().map_or(0, Vec::len);
        pane.child(
            row()
                .flex_wrap()
                .px(LG)
                .py(MD)
                .typeface(Type::Meta)
                .text_color(t.subtle)
                .child(format!("{} staged", sum.staged))
                .child(format!("{} unstaged", sum.unstaged))
                .child(format!("{} untracked", sum.untracked))
                .when(sum.conflicts > 0, |el| {
                    el.child(format!("{} conflicts", sum.conflicts))
                }),
        )
        .child(
            row()
                .bg(t.panel)
                .h(CONTROL)
                .px(LG)
                .typeface(Type::Label)
                .text_color(t.muted)
                .child("Path")
                .child(spacer())
                .child(div().w(SWATCH).child("Index"))
                .child(div().w(SWATCH).child("Worktree")),
        )
        .child(
            uniform_list(("changes", self.repo.session), count, move |range, _, _| {
                let Some(files) = snap.status.as_ref().and_then(|s| s.files.as_ref()) else {
                    return Vec::new();
                };
                files[range]
                    .iter()
                    .map(|file| {
                        let mut name = display(&file.path.to_string_lossy());
                        if let Some(old) = &file.original {
                            name = format!("{} → {name}", display(&old.to_string_lossy()))
                        }
                        row()
                            .w_full()
                            .px(LG)
                            .h(ROW)
                            .border_b_1()
                            .border_color(t.divider)
                            .child(div().flex_1().truncate().child(name))
                            .child(change(t, file.index))
                            .child(change(t, file.worktree))
                    })
                    .collect()
            })
            .flex_1()
            .min_h_0(),
        )
    }
}
#[cfg(not(feature = "gallery"))]
fn centered(t: Theme, title: &'static str, description: &'static str) -> Div {
    column()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(MD)
        .child(Icon::Check.draw(t.success).size(ROW))
        .child(empty(t, title, description))
}
#[cfg(not(feature = "gallery"))]
fn display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
            out.extend(c.escape_default())
        } else {
            out.push(c)
        }
    }
    out
}
#[cfg(not(feature = "gallery"))]
fn change(t: Theme, c: Change) -> Div {
    let (color, label) = match c {
        Change::Clean => (t.muted, "—"),
        Change::Added => (t.git.added, "Added"),
        Change::Deleted => (t.git.deleted, "Deleted"),
        Change::Modified => (t.git.modified, "Modified"),
        Change::Type => (t.git.modified, "Type change"),
        Change::Conflict => (t.git.conflicted, "Conflict"),
        Change::Renamed => (t.git.renamed, "Renamed"),
        Change::Copied => (t.git.copied, "Copied"),
        Change::Untracked => (t.git.untracked, "Untracked"),
        Change::Ignored => (t.git.ignored, "Ignored"),
    };
    div()
        .w(SWATCH)
        .typeface(Type::Meta)
        .text_color(color)
        .child(label)
}

#[cfg(test)]
#[path = "../../flux-git/tests/support/mod.rs"]
mod support;

#[cfg(test)]
mod tests {
    use super::{Shell, support::Fixture};
    use crate::{CloseRepo, OpenRepo, RefreshRepo, Session};
    use gpui::TestAppContext;

    #[gpui::test]
    fn picker_refresh_switch_and_close(cx: &mut TestAppContext) {
        let a = Fixture::new();
        let b = Fixture::new();
        a.write("a", "tracked");
        a.commit();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(flux_ui::Theme::new(false));
            cx.set_reduce_motion(true);
        });
        let (view, cx) = cx.add_window_view(Shell::new);
        cx.dispatch_action(OpenRepo);
        cx.simulate_path_prompt_response(|opts| {
            assert!(opts.directories && !opts.multiple);
            Some(vec![a.root.clone()])
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(
                view.read(cx).repo.current.as_ref().unwrap().1.location.root,
                a.root
            )
        });
        a.write("b", "new");
        cx.dispatch_action(RefreshRepo);
        cx.run_until_parked();
        cx.update(|_, cx| {
            view.update(cx, |s, cx| {
                assert_eq!(
                    s.repo
                        .current
                        .as_ref()
                        .unwrap()
                        .1
                        .status
                        .as_ref()
                        .unwrap()
                        .summary
                        .untracked,
                    1
                );
                s.refresh(flux_git::Refresh::Full, cx);
                let old = s.repo.generation;
                s.open_repository(b.root.clone(), cx);
                assert!(!s.repo.accepts(old));
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(
                view.read(cx).repo.current.as_ref().unwrap().1.location.root,
                b.root
            )
        });
        cx.dispatch_action(OpenRepo);
        cx.simulate_path_prompt_response(|_| None);
        cx.run_until_parked();
        cx.update(|_, cx| assert!(view.read(cx).repo.active()));
        cx.dispatch_action(CloseRepo);
        cx.run_until_parked();
        cx.update(|_, cx| {
            view.update(cx, |s, cx| {
                assert!(!s.repo.active() && s.repo.monitor.is_none() && s.repo.polling.is_none());
                s.open_repository(a.root.clone(), cx);
                s.close_repository(cx);
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert!(view.read(cx).repo.current.is_none()));
    }
}
