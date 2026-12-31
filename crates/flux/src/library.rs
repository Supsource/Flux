//! Repository organization, session persistence and explicit user operations.
use crate::{
    commands::Command,
    shell::{Overlay, Shell},
};
use flux_core::{
    Storage,
    registry::{Id, Registry, Sort},
};
use flux_git::{
    Cancel,
    provision::{CloneOptions, Create, Ignore, License, Operation, Request, Stage},
};
use flux_ui::*;
use gpui::{prelude::*, *};
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Path,
    Create,
    Clone,
    Switch,
    Edit(Id),
    Remove(Id),
    #[cfg(not(feature = "gallery"))]
    Group,
}
pub struct Library {
    pub data: Registry,
    pub missing: HashSet<Id>,
    pub closed: Option<Id>,
    pub opening: bool,
    pub relocate: Option<Id>,
    pub queue: VecDeque<PathBuf>,
    pub message: Option<String>,
    pub(crate) fields: [Entity<Input>; 4],
    pub(crate) selected_account: Option<(u64, String, String, u64)>,
    pub(crate) cloned: Option<(PathBuf, u64, u64)>,
    #[cfg(not(feature = "gallery"))]
    filter: Entity<Input>,
    #[cfg(not(feature = "gallery"))]
    visible: Arc<Vec<Id>>,
    flags: [bool; 5],
    ignore: usize,
    license: usize,
    job: Option<Cancel>,
    stage: Stage,
    pub(crate) store: Option<Arc<Storage>>,
    #[cfg(not(feature = "gallery"))]
    pub drafts: Option<Arc<flux_core::drafts::Drafts>>,
    #[cfg(not(feature = "gallery"))]
    draft_delay: Option<Task<()>>,
    #[cfg(not(feature = "gallery"))]
    draft_revision: u64,
    #[cfg(not(feature = "gallery"))]
    draft_written: Arc<Mutex<u64>>,
    revision: u64,
    saving: bool,
    modal: FocusHandle,
    written: Arc<Mutex<u64>>,
}
impl Library {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let fields = ["Name or query", "Destination parent", "Branch", "Source"]
            .map(|label| cx.new(|cx| Input::new(Field::Single, label, cx)));
        #[cfg(not(feature = "gallery"))]
        let filter = cx.new(|cx| Input::new(Field::Search, "Search repositories", cx));
        #[cfg(not(feature = "gallery"))]
        cx.subscribe(&filter, |s, _, _: &Edited, cx| {
            s.update_filter(cx);
            cx.notify()
        })
        .detach();
        for input in &fields {
            cx.subscribe(input, |s, _, _: &Edited, cx| {
                s.index = 0;
                cx.notify()
            })
            .detach()
        }
        Self {
            data: Registry::default(),
            selected_account: None,
            cloned: None,
            missing: Default::default(),
            closed: None,
            opening: false,
            relocate: None,
            queue: Default::default(),
            message: None,
            fields,
            #[cfg(not(feature = "gallery"))]
            filter,
            #[cfg(not(feature = "gallery"))]
            visible: Default::default(),
            flags: [false; 5],
            ignore: 0,
            license: 0,
            job: None,
            stage: Stage::Checking,
            store: None,
            #[cfg(not(feature = "gallery"))]
            drafts: None,
            #[cfg(not(feature = "gallery"))]
            draft_delay: None,
            #[cfg(not(feature = "gallery"))]
            draft_revision: 0,
            #[cfg(not(feature = "gallery"))]
            draft_written: Default::default(),
            revision: 0,
            saving: false,
            modal: cx.focus_handle(),
            written: Default::default(),
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel()
        }
    }
    #[cfg(not(feature = "gallery"))]
    pub fn flush_drafts(&self, cx: &App) -> Task<bool> {
        let store = self.store.clone();
        let revision = self.draft_revision;
        let written = self.draft_written.clone();
        let data = self.drafts.clone();
        cx.background_spawn(async move {
            if let (Some(store), Some(data)) = (store, data) {
                let Ok(mut last) = written.lock() else {
                    return false;
                };
                if *last < revision {
                    if store.save_drafts(&data).is_err() {
                        return false;
                    }
                    *last = revision;
                }
            }
            true
        })
    }
    pub fn flush(&self, cx: &App) -> Task<bool> {
        let store = self.store.clone();
        let revision = self.revision;
        let written = self.written.clone();
        let data = self.data.clone();
        cx.background_spawn(async move {
            if let Some(store) = store
                && revision > 0
            {
                let Ok(mut last) = written.lock() else {
                    return false;
                };
                if *last < revision {
                    if store.save_registry(&data).is_err() {
                        return false;
                    }
                    *last = revision;
                }
            }
            true
        })
    }
}
impl Shell {
    #[cfg(not(feature = "gallery"))]
    fn update_filter(&mut self, cx: &App) {
        let mut ids =
            self.lib
                .data
                .search(self.lib.filter.read(cx).value(), self.lib.data.sort, false);
        let r = &self.lib.data;
        if r.family_only
            && let Some(f) = r
                .active
                .and_then(|id| r.entries.get(&id))
                .and_then(|e| e.family.as_ref())
        {
            ids.retain(|id| r.entries[id].family.as_ref() == Some(f));
        }
        self.lib.visible = Arc::new(ids);
    }
    #[cfg(not(feature = "gallery"))]
    pub(super) fn save_message(
        &mut self,
        dir: &std::path::Path,
        subject: &str,
        body: &str,
        cx: &mut Context<Self>,
    ) {
        let clear = subject.is_empty() && body.is_empty();
        if self.lib.data.no_drafts && !clear {
            return;
        }
        let Some(d) = &mut self.lib.drafts else {
            return;
        };
        Arc::make_mut(d).set(dir, subject, body);
        self.lib.draft_revision += 1;
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(if clear { 0 } else { 300 }));
        self.lib.draft_delay = Some(cx.spawn(async move |weak, cx| {
            timer.await;
            let Ok(task) = weak.update(cx, |s, cx| s.lib.flush_drafts(cx)) else {
                return;
            };
            if !task.await {
                let _ = weak.update(cx, |s, cx| {
                    s.lib.message =
                        Some("Draft storage failed. Keep a copy before quitting.".into());
                    cx.notify()
                });
            }
        }));
    }
    pub(crate) fn pending_write(&mut self, id: Id, cx: &mut Context<Self>) -> bool {
        #[cfg(not(feature = "gallery"))]
        if self.stacks.writing
            || self.trees.writing
            || self.branches.writing
            || self.sync.running(id)
            || self
                .lib
                .data
                .entries
                .get(&id)
                .is_some_and(|e| self.review.writes_to(std::path::Path::new(&e.identity)))
        {
            self.lib.message =
                Some("Wait for the pending operation before closing this repository.".into());
            cx.notify();
            return true;
        }
        #[cfg(feature = "gallery")]
        let _ = (id, cx);
        false
    }
    pub fn persist(&mut self, cx: &mut Context<Self>) {
        #[cfg(not(feature = "gallery"))]
        self.update_filter(cx);
        self.lib.revision += 1;
        self.schedule_save(cx);
        cx.notify()
    }
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        if self.lib.store.is_some() && !self.lib.saving {
            self.lib.saving = true;
            let revision = self.lib.revision;
            let task = self.lib.flush(cx);
            cx.spawn(async move |weak, cx| {
                let saved = task.await;
                let _ = weak.update(cx, |s, cx| {
                    s.lib.saving = false;
                    if !saved {
                        s.lib.message = Some("Could not save repository library".into());
                        cx.notify()
                    }
                    if s.lib.revision != revision {
                        s.schedule_save(cx)
                    }
                });
            })
            .detach();
        }
        cx.notify()
    }
    pub fn restore_library(&mut self, cx: &mut Context<Self>) {
        let load = cx.background_spawn(async {
            let store = Storage::discover()?;
            let r = store.load_registry()?;
            let drafts = store.load_drafts().ok();
            Ok::<_, std::io::Error>((store, r, drafts))
        });
        cx.spawn(async move |weak, cx| {
            let result = load.await;
            let _ =
                weak.update(cx, |s, cx| {
                    match result {
                        Ok((store, r,drafts)) if s.lib.revision == 0 => {
                            #[cfg(not(feature="gallery"))]
                            {
                                s.lib.drafts=drafts.map(Arc::new);
                                if s.lib.drafts.is_none(){s.lib.message=Some("Draft file unavailable. Original preserved. Drafts are session-only.".into());}
                            }
                            #[cfg(feature="gallery")]
                            drop(drafts);
                            s.lib.store = Some(Arc::new(store));
                            s.lib.data = r;
                            #[cfg(not(feature = "gallery"))]
                            s.update_filter(cx);
                        }
                        _ => s.lib.message = Some(
                            "Library unavailable. Original preserved. Changes are session-only."
                                .into(),
                        ),
                    }
                    let paths: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
                    if !s.lib.opening {
                        if paths.is_empty() {
                            s.resume(cx)
                        } else {
                            s.open_many(paths, cx)
                        }
                    }
                    cx.notify()
                });
        })
        .detach()
    }
    pub fn open_many(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.lib.queue = paths.into();
        self.lib.relocate = None;
        if let Some(p) = self.lib.queue.pop_front() {
            self.open_repository(p, cx)
        }
    }
    pub fn resume(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.lib.data.active {
            self.select_repo(id, cx)
        }
        cx.notify()
    }
    pub(crate) fn select_repo(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(e) = self.lib.data.entries.get(&id) {
            self.open_many(vec![e.root.clone().into()], cx)
        }
    }
    #[cfg(not(feature = "gallery"))]
    fn close_id(&mut self, id: Id, cx: &mut Context<Self>) {
        if self.pending_write(id, cx) {
            return;
        }
        if self.lib.data.active == Some(id) {
            self.lib.opening = false;
            self.lib.relocate = None;
            self.lib.queue.clear();
            self.close_repository(cx)
        } else {
            self.repo.discard(id, cx);
            self.lib.closed = Some(id);
            self.lib.data.close(id);
            #[cfg(not(feature = "gallery"))]
            self.review.forget(id);
            self.persist(cx)
        }
    }
    pub(crate) fn favorite(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(e) = self.lib.data.entries.get_mut(&id) {
            e.favorite = !e.favorite;
            self.persist(cx)
        }
    }
    pub(crate) fn show(&mut self, p: Panel, w: &mut Window, cx: &mut Context<Self>) {
        self.lib.selected_account = None;
        self.lib.flags = [false; 5];
        self.lib.ignore = 0;
        self.lib.license = 0;
        let mut values = [String::new(), String::new(), String::new(), String::new()];
        if p == Panel::Create {
            values[2] = "main".into()
        }
        if let Panel::Edit(id) = p
            && let Some(e) = self.lib.data.entries.get(&id)
        {
            values[0] = e.alias.clone();
            values[1] = e.group.clone()
        }
        for (field, text) in self.lib.fields.iter().zip(values) {
            field.update(cx, |f, cx| f.set_value(&text, w, cx))
        }
        self.open(Overlay::Library(p), w, cx);
        if matches!(p, Panel::Remove(_)) {
            w.focus(&self.lib.modal, cx)
        } else {
            w.focus(
                &self.lib.fields[if p == Panel::Clone && self.lib.selected_account.is_none() {
                    3
                } else {
                    0
                }]
                .focus_handle(cx),
                cx,
            )
        }
    }
    pub fn sidebar_enter(&mut self, w: &Window, cx: &mut Context<Self>) -> bool {
        #[cfg(not(feature = "gallery"))]
        if self.lib.filter.focus_handle(cx).is_focused(w) {
            if let Some(&id) = self.lib.visible.first() {
                self.select_repo(id, cx)
            }
            return true;
        }
        #[cfg(feature = "gallery")]
        let _ = (w, cx);
        false
    }
    pub fn library_command(
        &mut self,
        cmd: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let active = self.lib.data.active;
        match cmd {
            Command::Create => self.show(Panel::Create, w, cx),
            Command::CloneRepo => self.show(Panel::Clone, w, cx),
            Command::Path => self.show(Panel::Path, w, cx),
            Command::Switch => self.show(Panel::Switch, w, cx),
            Command::Manage | Command::Remove | Command::Favorite | Command::Reveal => {
                if let Some(id) = active {
                    match cmd {
                        Command::Manage => self.show(Panel::Edit(id), w, cx),
                        Command::Remove => self.show(Panel::Remove(id), w, cx),
                        Command::Favorite => self.favorite(id, cx),
                        _ => cx.reveal_path(std::path::Path::new(&self.lib.data.entries[&id].root)),
                    }
                }
            }
            Command::Restore => {
                self.lib.data.no_restore ^= true;
                self.lib.message = Some(format!(
                    "Restore previous tabs: {}",
                    if self.lib.data.no_restore {
                        "off"
                    } else {
                        "on"
                    }
                ));
                self.persist(cx)
            }
            Command::Next | Command::Previous => {
                let tabs = &self.lib.data.tabs;
                if let Some(i) = tabs.iter().position(|id| Some(*id) == active) {
                    let n = tabs.len();
                    self.select_repo(
                        tabs[if cmd == Command::Next {
                            (i + 1) % n
                        } else {
                            (i + n - 1) % n
                        }],
                        cx,
                    )
                }
            }
            Command::Reopen => {
                if let Some(id) = self.lib.closed.take() {
                    self.select_repo(id, cx)
                } else {
                    self.lib.message = Some("No recently closed tabs".into());
                    cx.notify()
                }
            }
            _ => return false,
        }
        true
    }
    pub(crate) fn browse(&mut self, relocate: Option<Id>, w: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        let panel = self.overlay;
        cx.spawn_in(w, async move |weak, cx| {
            if let Ok(Ok(Some(mut paths))) = selection.await
                && let Some(path) = paths.pop()
            {
                let _ = weak.update_in(cx, |s, w, cx| {
                    if s.overlay != panel {
                        return;
                    }
                    if let Some(id) = relocate {
                        s.dismiss(w, cx);
                        s.lib.queue.clear();
                        s.lib.relocate = Some(id);
                        s.open_repository(path, cx)
                    } else if let Some(text) = path.to_str() {
                        s.lib.fields[1].update(cx, |f, cx| f.set_value(text, w, cx))
                    }
                });
            }
        })
        .detach()
    }
    fn matches(&self, cx: &App) -> Vec<Id> {
        self.lib
            .data
            .search(self.lib.fields[0].read(cx).value(), Sort::Recent, true)
    }
    pub fn library_key(
        &mut self,
        p: Panel,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match key {
            "up" | "down" if p == Panel::Switch => {
                let n = self.matches(cx).len().max(1);
                self.index = if key == "up" {
                    (self.index + n - 1) % n
                } else {
                    (self.index + 1) % n
                }
            }
            "tab" => {
                if shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
                if !self.lib.modal.contains_focused(w, cx) {
                    w.focus(&self.lib.modal, cx);
                    if !matches!(p, Panel::Remove(_)) {
                        w.focus(
                            &self.lib.fields[if p == Panel::Clone
                                && self.lib.selected_account.is_none()
                            {
                                3
                            } else {
                                0
                            }]
                            .focus_handle(cx),
                            cx,
                        )
                    } else {
                        w.focus_next(cx)
                    }
                }
            }
            "enter"
                if !matches!(p, Panel::Remove(_))
                    && self
                        .lib
                        .fields
                        .iter()
                        .any(|f| f.focus_handle(cx).is_focused(w)) =>
            {
                self.submit(p, w, cx)
            }
            _ => return false,
        }
        true
    }
    fn submit(&mut self, p: Panel, w: &mut Window, cx: &mut Context<Self>) {
        let [name, parent, branch, source] = self
            .lib
            .fields
            .each_ref()
            .map(|f| f.read(cx).value().to_owned());
        if p == Panel::Switch {
            if let Some(&id) = self.matches(cx).get(self.index) {
                self.dismiss(w, cx);
                self.select_repo(id, cx)
            }
            return;
        }
        if p == Panel::Path && name.trim().is_empty() {
            return;
        }
        if matches!(p, Panel::Clone | Panel::Create)
            && (name.trim().is_empty()
                || parent.trim().is_empty()
                || (p == Panel::Clone && source.trim().is_empty())
                || (p == Panel::Create && branch.trim().is_empty()))
        {
            return;
        }
        if p == Panel::Clone {
            self.lib.fields[3].update(cx, |f, cx| f.clear(w, cx));
        }
        self.dismiss(w, cx);
        match p {
            Panel::Switch => (),
            Panel::Path => self.open_many(vec![name.into()], cx),
            #[cfg(not(feature = "gallery"))]
            Panel::Group => {
                self.lib.data.group("", &name);
                self.persist(cx)
            }
            Panel::Edit(id) => {
                self.lib.data.group("", &parent);
                if let Some(e) = self.lib.data.entries.get_mut(&id) {
                    e.alias = name.trim().into();
                    e.group = parent.trim().into()
                }
                self.persist(cx)
            }
            Panel::Remove(id) => {
                if self.pending_write(id, cx) {
                    return;
                }
                let active = self.lib.data.active == Some(id);
                self.repo.discard(id, cx);
                self.lib.data.remove(id);
                self.lib.missing.remove(&id);
                self.lib.closed = None;
                self.lib.queue.clear();
                self.lib.relocate = None;
                if active {
                    #[cfg(not(feature = "gallery"))]
                    self.review.suspend(cx);
                    self.repo.stop(cx);
                    self.lib.opening = false;
                    self.resume(cx)
                }
                #[cfg(not(feature = "gallery"))]
                self.review.forget(id);
                self.persist(cx)
            }
            Panel::Create | Panel::Clone => {
                let [readme, existing, nested, _, shallow] = self.lib.flags;
                let operation = if p == Panel::Create {
                    Operation::Create(Create {
                        branch,
                        readme,
                        existing,
                        nested,
                        ignore: [
                            Ignore::None,
                            Ignore::Rust,
                            Ignore::Node,
                            Ignore::Python,
                            Ignore::Go,
                            Ignore::Java,
                            Ignore::General,
                        ][self.lib.ignore],
                        license: [License::None, License::Mit, License::Isc][self.lib.license],
                    })
                } else {
                    Operation::Clone(CloneOptions {
                        source,
                        branch: if self.lib.flags[3] {
                            branch
                        } else {
                            String::new()
                        },
                        shallow: shallow && self.lib.flags[3],
                    })
                };
                self.provision(
                    Request {
                        parent: parent.into(),
                        name,
                        operation,
                    },
                    cx,
                )
            }
        }
    }
    fn provision(&mut self, req: Request, cx: &mut Context<Self>) {
        if self.lib.job.is_some() {
            self.lib.message = Some("Wait for the current operation to finish.".into());
            cx.notify();
            return;
        }
        let dest = req.parent.join(&req.name);
        let selected = self
            .lib
            .selected_account
            .take()
            .filter(|_| matches!(req.operation, Operation::Clone(_)));
        let associate = selected.as_ref().map(|v| (v.0, v.3));
        self.lib.message = None;
        let cancel = Cancel::default();
        self.lib.job = Some(cancel.clone());
        self.lib.stage = Stage::Checking;
        let (tx, rx) = std::sync::mpsc::channel();
        let task = cx.background_spawn(async move {
            let credential = if let Some((id, url, _, repo_id)) = selected {
                if !matches!(&req.operation, Operation::Clone(o) if o.source==url) {
                    return Err("Source changed. Select the GitHub repository again.".to_string());
                }
                let store = flux_core::Storage::discover().map_err(|_| "Profile unavailable")?;
                Some(
                    flux_auth::Service::new(store.accounts_path())
                        .clone_credential(id, &url, repo_id, &cancel)
                        .map_err(|e| e.message())?,
                )
            } else {
                None
            };
            req.run_with(&cancel, credential, |stage| {
                let _ = tx.send(stage);
            })
            .map_err(|e| e.to_string())
        });
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let mut done = false;
                loop {
                    match rx.try_recv() {
                        Ok(stage) => {
                            let _ = weak.update(cx, |s, cx| {
                                s.lib.stage = stage;
                                cx.notify()
                            });
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            done = true;
                            break;
                        }
                        Err(_) => break,
                    }
                }
                if done {
                    break;
                }
            }
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.lib.job = None;
                match result {
                    Ok(path) => {
                        s.lib.cloned = associate.map(|(id, r)| (path.clone(), id, r));
                        s.open_many(vec![path], cx)
                    }
                    Err(e) => {
                        s.lib.message = Some(format!(
                            "{} Inspect {} for any partial output.",
                            e,
                            dest.display()
                        ))
                    }
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
}
mod views;
#[cfg(test)]
mod tests {
    use super::{Overlay, Panel, Shell};
    use crate::{
        CloneRepoAction, CreateAction, NextAction, Session, SwitchAction, commands::Command,
        repository::support::Fixture,
    };
    use gpui::{Focusable, TestAppContext};

    #[gpui::test]
    fn dialogs_switcher_and_removal(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(flux_ui::Theme::new(false));
            cx.set_reduce_motion(true);
        });
        let (view, cx) = cx.add_window_view(Shell::new);
        cx.dispatch_action(CreateAction);
        cx.simulate_input("Example");
        cx.update(|w, cx| {
            let s = view.read(cx);
            assert!(s.overlay == Some(Overlay::Library(Panel::Create)));
            assert!(s.lib.fields[0].focus_handle(cx).is_focused(w));
            assert_eq!(s.lib.fields[0].read(cx).value(), "Example");
            assert_eq!(s.lib.fields[2].read(cx).value(), "main");
            assert_eq!(s.lib.license, 0);
        });
        cx.simulate_keystrokes("escape");
        cx.dispatch_action(CloneRepoAction);
        cx.update(|w, cx| assert!(view.read(cx).lib.fields[3].focus_handle(cx).is_focused(w)));
        cx.simulate_keystrokes("escape");
        let a = Fixture::new();
        let b = Fixture::new();
        a.write("one", "one");
        a.commit();
        let before = std::fs::read(a.root.join(".git/index")).unwrap();
        cx.update(|_, cx| {
            view.update(cx, |s, cx| {
                s.open_many(vec![a.root.clone(), b.root.clone(), a.root.clone()], cx)
            })
        });
        cx.run_until_parked();
        let id = cx.update(|w, cx| {
            view.update(cx, |s, cx| {
                assert_eq!(s.lib.data.tabs.len(), 2);
                let id = s.lib.data.active.unwrap();
                s.execute(Command::Favorite, w, cx);
                s.lib.data.entries.get_mut(&id).unwrap().alias = "Beacon".into();
                id
            })
        });
        cx.dispatch_action(NextAction);
        cx.run_until_parked();
        cx.update(|_, cx| assert_ne!(view.read(cx).lib.data.active, Some(id)));
        cx.dispatch_action(SwitchAction);
        cx.simulate_input("bcn");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |s, cx| {
                assert_eq!(s.lib.data.active, Some(id));
                assert!(s.overlay.is_none());
                s.open_many(vec![a.temp.path().join("missing")], cx);
                s.show(Panel::Edit(id), w, cx);
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.update(|w, cx| {
            view.update(cx, |s, cx| {
                assert_eq!(s.lib.data.active, Some(id));
                assert!(s.repo.ready());
                s.execute(Command::Remove, w, cx);
                assert!(s.overlay == Some(Overlay::Library(Panel::Remove(id))));
                s.submit(Panel::Remove(id), w, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert!(!view.read(cx).lib.data.entries.contains_key(&id)));
        assert_eq!(std::fs::read(a.root.join(".git/index")).unwrap(), before);
        assert_eq!(std::fs::read(a.root.join("one")).unwrap(), b"one");
    }
}
