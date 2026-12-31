//! One live watcher, a bounded inactive cache, and a serialized refresh queue.
use crate::shell::Shell;
use flux_core::registry::Id;
use flux_git::{Cancel, Error, Monitor, Options, Refresh, Repository, Snapshot};
#[cfg(not(feature = "gallery"))]
use flux_git::{Head, Kind};
#[cfg(not(feature = "gallery"))]
use flux_ui::*;
use gpui::{prelude::*, *};
use std::collections::VecDeque;
use std::{path::PathBuf, sync::Arc, time::Duration};

type Loaded = (Arc<Repository>, Arc<Snapshot>);
#[derive(Default)]
pub(crate) struct Workspace {
    path: Option<PathBuf>,
    session: usize,
    generation: u64,
    running: Option<Cancel>,
    pending: Option<Refresh>,
    pub(crate) current: Option<Loaded>,
    parked: VecDeque<(Id, Loaded)>,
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
    pub fn discard(&mut self, id: Id, cx: &App) {
        if let Some(i) = self.parked.iter().position(|(key, _)| *key == id) {
            let old = self.parked.remove(i);
            cx.background_spawn(async move { drop(old) }).detach();
        }
    }
    fn park(&mut self, id: Id, cx: &App) {
        let Some(value) = self.current.take() else {
            return;
        };
        self.discard(id, cx);
        // Never retain large change sets while a tab sleeps.
        if value
            .1
            .status
            .as_ref()
            .and_then(|s| s.files.as_ref())
            .is_some_and(|v| v.len() > 2000)
        {
            cx.background_spawn(async move { drop(value) }).detach();
            return;
        }
        if self.parked.len() >= 3 {
            let old = self.parked.pop_front();
            cx.background_spawn(async move { drop(old) }).detach();
        }
        self.parked.push_back((id, value));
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
            multiple: true,
            prompt: Some("Open Repository".into()),
        });
        cx.spawn(async move |weak, cx| {
            let choice = selection.await;
            let _ = weak.update(cx, |s, cx| match choice {
                Ok(Ok(Some(paths))) => s.open_many(paths, cx),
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
        if let Some(id) = self.lib.data.active
            && self.pending_write(id, cx)
        {
            return;
        }
        #[cfg(not(feature = "gallery"))]
        {
            self.sync.deactivate(cx);
            self.branches.invalidate();
            self.history.leave(cx);
        }
        if self.lib.opening {
            self.lib.queue.clear();
            self.lib.opening = false;
            self.lib.relocate = None;
            #[cfg(not(feature = "gallery"))]
            self.review.suspend(cx);
            self.repo.stop(cx);
            self.resume(cx);
            return;
        }
        #[cfg(not(feature = "gallery"))]
        self.review.suspend(cx);
        self.repo.stop(cx);
        if let Some(id) = self.lib.data.active {
            self.lib.closed = Some(id);
            self.lib.data.close(id);
            #[cfg(not(feature = "gallery"))]
            self.review.forget(id);
            self.persist(cx);
        }
        self.resume(cx);
        cx.notify()
    }
    pub(crate) fn open_repository(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        #[cfg(not(feature = "gallery"))]
        {
            self.sync.deactivate(cx);
            self.branches.invalidate();
            self.history.park(cx);
        }
        if let Some(id) = self.lib.data.active
            && !self.lib.opening
            && self.repo.error.is_none()
        {
            self.repo.park(id, cx);
        }
        self.lib.opening = true;
        #[cfg(not(feature = "gallery"))]
        self.review.suspend(cx);
        self.repo.stop(cx);
        if let Some(i) = self
            .repo
            .parked
            .iter()
            .position(|(_, (_, snap))| snap.location.root == path)
        {
            self.repo.current = self.repo.parked.remove(i).map(|(_, value)| value);
        }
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
        let expected = self
            .lib
            .data
            .entries
            .values()
            .find(|e| e.root == path)
            .map(|e| e.identity.clone());
        tracing::debug!(generation, ?scope, "starting inspection");
        state.error = None;
        let options = Options {
            #[cfg(not(feature = "gallery"))]
            ignored: self.review.ignored,
            ..Default::default()
        };
        let task = cx.background_spawn(async move {
            let repo = match &prior {
                Some((repo, _)) if scope == Refresh::Files => repo.clone(),
                _ => Arc::new(Repository::open(&path, &cancel)?),
            };
            if expected.is_some_and(|id| id != repo.location().git_dir) {
                return Err(Error::Changed);
            }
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
                    repo.refresh_files(&last, generation, options, &cancel)?
                }
                _ => repo.snapshot(generation, options, &cancel)?,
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
        let mut result = result;
        let opening = (self.lib.opening
            || self.repo.current.is_none() && self.lib.data.active.is_none())
            && self.repo.accepts(generation);
        if opening {
            self.lib.opening = false;
            let relocate = self.lib.relocate.take();
            if let Ok(value) = &result {
                let l = value.repo.location();
                if let Some(id) = self.lib.data.record(&l.root, &l.git_dir, relocate) {
                    if let Some(e) = self.lib.data.entries.get_mut(&id) {
                        e.family = Some(l.common_dir.clone().into_os_string())
                    }
                    if self
                        .lib
                        .cloned
                        .as_ref()
                        .is_some_and(|(p, _, _)| *p == l.root)
                        && let Some((_, user, r)) = self.lib.cloned.take()
                        && let Some(e) = self.lib.data.entries.get_mut(&id)
                    {
                        e.hosted.insert("origin".into(), (user, r));
                        e.github = Some(user)
                    }
                    self.repo.discard(id, cx);
                    self.lib.missing.remove(&id);
                    self.persist(cx);
                } else {
                    result = Err(Error::Destination)
                }
            }
        }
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
                    if let Some(id) = self.lib.data.active {
                        self.lib.missing.remove(&id);
                    }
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
                    if let Some(path) = &state.path
                        && let Some((&id, _)) =
                            self.lib.data.entries.iter().find(|(_, v)| v.root == *path)
                    {
                        self.lib.missing.insert(id);
                    }
                    if opening
                        && let Some(id) = self.lib.data.active
                        && let Some(entry) = self.lib.data.entries.get(&id)
                        && Some(entry.root.as_os_str())
                            != state.path.as_ref().map(|p| p.as_os_str())
                    {
                        self.lib.message = Some(e.message().into());
                        let previous = state.current.take();
                        cx.background_spawn(async move { drop(previous) }).detach();
                        state.path = Some(entry.root.clone().into());
                        state.pending = Some(Refresh::Full);
                    }
                    if e == Error::Changed && files_only {
                        // A file event can race a checkout. Reopen once to reconcile metadata.
                        state.pending = Some(Refresh::Full);
                    }
                }
            }
        }
        if opening && let Some(path) = self.lib.queue.pop_front() {
            self.open_repository(path, cx);
            return;
        }
        let pending = state.pending.take();
        #[cfg(not(feature = "gallery"))]
        if state.accepts(generation) {
            if state.error.is_none() {
                self.sync_review(cx);
                self.inspect_remotes(cx)
            } else {
                self.review.suspend(cx)
            }
        }
        if let Some(scope) = pending {
            self.refresh(scope, cx)
        }
        cx.notify();
    }
}
#[cfg(not(feature = "gallery"))]
impl Shell {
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
        // Keep the navigation focus in the dispatch tree when the timeline gives way to a diff.
        let mut pane = column()
            .track_focus(&self.history.focus)
            .flex_1()
            .min_w_0()
            .gap_0();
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
                        .when_some(self.lib.data.active, |el, id| {
                            el.child(
                                action(
                                    t,
                                    "locate",
                                    cx.listener(move |s, _, w, cx| s.browse(Some(id), w, cx)),
                                )
                                .child("Locate…"),
                            )
                        })
                        .when(error == Error::NotRepository, |el| {
                            el.child(
                                action(
                                    t,
                                    "init",
                                    cx.listener(|s, _, w, cx| {
                                        s.execute(crate::commands::Command::Create, w, cx)
                                    }),
                                )
                                .child("Create…"),
                            )
                        })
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
                    .h(ROW)
                    .px(MD)
                    .flex_none()
                    .child(div().truncate().typeface(Type::Label).child(title))
                    .child(
                        action(
                            t,
                            "switch-branch",
                            cx.listener(|s, _, w, cx| {
                                s.branches(crate::branches::Action::Quick, w, cx)
                            }),
                        )
                        .max_w(MENU)
                        .aria_label("Switch branch")
                        .child(Icon::Branch.draw(t.accent))
                        .child(div().truncate().text_color(t.accent).child(head))
                        .child("⌄")
                        .tooltip(tooltip(t, "Switch branch · F2")),
                    )
                    .child(
                        action(
                            t,
                            "worktrees",
                            cx.listener(|s, _, w, cx| s.worktrees(false, None, w, cx)),
                        )
                        .child("Worktrees")
                        .tooltip(tooltip(t, "Manage worktrees · Shift F11")),
                    )
                    .when(snap.location.kind != Kind::WorkingTree, |el| {
                        el.child(badge(t, format!("{:?}", snap.location.kind)))
                    })
                    .when_some(meta.operation, |el, op| {
                        el.child(badge(t, format!("{op:?} in progress")))
                    })
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(t.muted)
                            .typeface(Type::Meta)
                            .child(meta.head.commit().map_or_else(
                                || "No commits yet".into(),
                                |v| {
                                    format!(
                                        "{:.8}  {}",
                                        v.id.0,
                                        display(&String::from_utf8_lossy(&v.summary))
                                    )
                                },
                            )),
                    )
                    .when(state.running.is_some(), |e| {
                        e.child(spinner(t.muted, "refresh", cx.reduce_motion()))
                    })
                    .when_some(
                        self.branches
                            .stop
                            .as_ref()
                            .filter(|(path, _)| *path == snap.location.git_dir)
                            .map(|(_, c)| c.clone()),
                        |el, c| {
                            el.child(
                                action(
                                    t,
                                    "cancel-branch",
                                    cx.listener(move |_, _, _, cx| {
                                        c.cancel();
                                        cx.notify()
                                    }),
                                )
                                .child("Cancel branch job"),
                            )
                        },
                    )
                    .child(
                        action(
                            t,
                            "history",
                            cx.listener(|s, _, w, cx| s.toggle_history(w, cx)),
                        )
                        .child(Icon::History.draw(t.accent))
                        .child(if self.history.active {
                            "Changes"
                        } else {
                            "History"
                        }),
                    )
                    .when(!self.review.comparing(), |e| {
                        e.child(
                            action(
                                t,
                                "ops",
                                cx.listener(|s, _, w, cx| {
                                    s.timeline(crate::history::Action::Stashes, w, cx)
                                }),
                            )
                            .child("Stashes"),
                        )
                    })
                    .child(self.sync_button(t, cx))
                    .child(refresh)
                    .child(close),
            )
            .when(state.watch_failed, |el| {
                el.child(
                    message(Icon::Warning, t.warning, Error::Watcher.message())
                        .px(LG)
                        .pb(SM),
                )
            })
            .child(divider(t));
        if self.history.active && !self.review.comparing() {
            return pane.child(self.history_view(t, cx));
        }
        if self.review.comparing() {
            return pane.child(self.comparison_view(t, cx));
        }
        let Some(status) = &snap.status else {
            return pane.child(centered(t, "Bare repository", "There is no working tree."));
        };
        if self.lib.opening {
            return pane.child("Rechecking…");
        }

        let pane = pane.when(
            status.summary.conflicts > 0 || snap.metadata.operation.is_some(),
            |pane| {
                pane.child(
                    row()
                        .px(SM)
                        .h(BAR)
                        .bg(t.panel)
                        .child(Icon::Warning.draw(t.warning))
                        .child(format!(
                            "{} · {} unresolved",
                            snap.metadata
                                .operation
                                .map_or("Index".into(), |v| format!("{v:?}")),
                            status.summary.conflicts
                        ))
                        .child(spacer())
                        .child(
                            action(
                                t,
                                "resolve",
                                cx.listener(|s, _, w, cx| {
                                    s.timeline(crate::history::Action::Conflicts, w, cx)
                                }),
                            )
                            .child("Resolve conflicts…"),
                        ),
                )
            },
        );
        pane.child(self.write_bar(t, status, cx))
            .child(divider(t))
            .child(self.changes_view(t, status, cx))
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
pub(crate) fn display(text: &str) -> String {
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
#[cfg(test)]
#[path = "../../flux-git/tests/support/mod.rs"]
pub(crate) mod support;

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
            assert!(opts.directories && opts.multiple);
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
            assert_eq!(view.read(cx).lib.data.tabs.len(), 2);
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
            assert_eq!(
                view.read(cx).repo.current.as_ref().unwrap().1.location.root,
                a.root
            )
        });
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
