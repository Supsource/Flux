//! Repository-bound remote reviews and jobs. Never resolve credentials while rendering.
use crate::shell::{Overlay, Shell};
use flux_core::{Storage, branches::Pending, registry::Id};
use flux_git::{
    Cancel, Refresh,
    remote::{Divergence, Edit, Issue, Operation, Outcome, Stage, State as RemoteState},
};
use flux_ui::*;
use gpui::{prelude::*, *};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Manage,
    Add,
    Urls,
    Rename,
    Remove,
    Fetch,
    All,
    Pull,
    Push,
    Publish,
    Track,
    Lease,
    Verify,
    Refresh,
    Cancel,
}
impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Manage => "Remotes",
            Self::Add => "Add remote",
            Self::Urls => "Edit URLs",
            Self::Rename => "Rename remote",
            Self::Remove => "Remove remote",
            Self::Fetch => "Fetch",
            Self::All => "Fetch all",
            Self::Pull => "Pull · fast-forward only",
            Self::Push => "Push",
            Self::Publish => "Publish branch",
            Self::Track => "Set upstream",
            Self::Lease => "Force with lease",
            Self::Verify => "Verify push destination",
            Self::Refresh => "Refresh",
            Self::Cancel => "Cancel",
        }
    }
    fn network(self) -> bool {
        matches!(
            self,
            Self::Fetch
                | Self::All
                | Self::Pull
                | Self::Push
                | Self::Publish
                | Self::Lease
                | Self::Verify
        )
    }
    fn push_url(self) -> bool {
        matches!(
            self,
            Self::Push | Self::Publish | Self::Lease | Self::Verify
        )
    }
}
struct Job {
    cancel: Cancel,
    stage: Stage,
}
struct Review {
    id: Id,
    state: Arc<RemoteState>,
    name: String,
    action: Action,
    prune: bool,
    tags: bool,
    track: bool,
    account: Option<u64>,
}
pub struct Panel {
    pub(super) focus: FocusHandle,
    review_id: u64,
    current: Option<Arc<RemoteState>>,
    generation: u64,
    reading: Option<Cancel>,
    problem: Option<&'static str>,
    review: Option<Review>,
    fields: [Entity<Input>; 3],
    accounts: flux_auth::Accounts,
    jobs: HashMap<Id, Job>,
    last: HashMap<(Id, String), Instant>,
    uncertain: Option<Pending>,
}
impl Panel {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let fields = ["Remote or branch", "Fetch URL", "Optional push URL"]
            .map(|s| cx.new(|cx| Input::new(Field::Single, s, cx)));
        for input in &fields {
            cx.subscribe(input, |_, _, _: &Edited, cx| cx.notify())
                .detach()
        }
        Self {
            current: None,
            focus: cx.focus_handle(),
            review_id: 0,
            generation: 0,
            reading: None,
            problem: None,
            review: None,
            fields,
            accounts: Default::default(),
            jobs: Default::default(),
            last: Default::default(),
            uncertain: Default::default(),
        }
    }
    pub(super) fn unreview(&mut self, cx: &App) {
        self.review_id += 1;
        let old = self.review.take();
        cx.background_spawn(async move { drop(old) }).detach()
    }
    pub(super) fn deactivate(&mut self, cx: &App) {
        self.generation += 1;
        if let Some(c) = self.reading.take() {
            c.cancel()
        }
        let old = self.current.take();
        cx.background_spawn(async move { drop(old) }).detach();
        self.unreview(cx);
    }
    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }
    pub fn running(&self, id: Id) -> bool {
        self.jobs.contains_key(&id)
    }
    pub fn stop(&self) {
        if let Some(c) = &self.reading {
            c.cancel()
        }
        for job in self.jobs.values() {
            job.cancel.cancel()
        }
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.stop()
    }
}

enum Work {
    Config(Edit),
    Network(Operation),
    All,
}
enum Problem {
    Journal,
    Engine(Issue),
    Auth(flux_auth::Error),
    Batch(usize, Issue),
}
impl Problem {
    fn message(&self) -> String {
        match self {
            Self::Journal=>"Publication record unavailable or unresolved. Verify the original destination and branch before pushing.".into(),Self::Engine(e) => e.message().into(),
            Self::Auth(e) => e.message().into(),
            Self::Batch(i, e) => format!("{i} remotes completed. {}", e.message()),
        }
    }
}
struct Request {
    id: Id,
    state: Arc<RemoteState>,
    name: String,
    branch: String,
    account: Option<u64>,
    work: Work,
}
fn profile(state: &RemoteState) -> Result<Storage, Problem> {
    if cfg!(test) {
        return Ok(Storage::isolated(state.common().join("qa-profile")));
    }
    Storage::discover().map_err(|_| Problem::Journal)
}
impl Request {
    fn run(self, c: &Cancel, progress: impl Fn(Stage)) -> Result<Outcome, Problem> {
        let err = Problem::Engine;
        let _publication = if matches!(&self.work, Work::Config(_))
            || matches!(&self.work,Work::Network(op) if op.push_url())
        {
            Some(
                profile(&self.state)?
                    .publication_lock(self.state.common())
                    .map_err(|_| Problem::Journal)?,
            )
        } else {
            None
        };
        match self.work {
            Work::Config(edit) => {
                if !matches!(edit, Edit::Track { .. } | Edit::Add { .. })
                    && profile(&self.state)?
                        .pending(self.state.common())
                        .map_err(|_| Problem::Journal)?
                        .is_some()
                {
                    return Err(Problem::Journal);
                }
                self.state
                    .edit(edit, c)
                    .map(|_| Outcome::Current)
                    .map_err(err)
            }
            Work::All => {
                let mut changes = flux_git::remote::Changes::default();
                for (i, r) in self.state.remotes.iter().enumerate() {
                    let result = (|| {
                        let repo = flux_git::Repository::open(self.state.root(), c)?;
                        let snap = repo.snapshot(0, Default::default(), c)?;
                        let state = RemoteState::inspect(Arc::new(snap), c)?;
                        if state.remotes != self.state.remotes {
                            return Err(Issue::UnsafeConfig);
                        }
                        state.execute(
                            &r.name,
                            "",
                            Operation::Fetch {
                                prune: false,
                                tags: false,
                            },
                            None,
                            c,
                            &progress,
                        )
                    })()
                    .map_err(|e| Problem::Batch(i, e))?;
                    if let Outcome::Fetched(v) = result {
                        changes.new += v.new;
                        changes.updated += v.updated;
                        changes.forced += v.forced
                    }
                }
                Ok(Outcome::Fetched(changes))
            }
            Work::Network(op) => {
                let destination = op
                    .push_url()
                    .then(|| self.state.publication_destination(&self.name, &self.branch))
                    .transpose()
                    .map_err(err)?;
                let key = if let Some(id) = self.account {
                    let url = self
                        .state
                        .credential_destination(&self.name, &op, c)
                        .map_err(err)?;
                    progress(Stage::Authenticating);
                    let storage = flux_core::Storage::discover()
                        .map_err(|_| Problem::Auth(flux_auth::Error::Metadata))?;
                    Some(
                        flux_auth::Service::new(storage.accounts_path())
                            .credential(id, url, c)
                            .map_err(Problem::Auth)?,
                    )
                } else {
                    None
                };
                let common = self.state.common();
                let write = op.writes_remote();
                let journal = if let Some(endpoint) = destination {
                    let store = profile(&self.state)?;
                    if write {
                        let (kind, expected) = match &op {
                            Operation::Lease { expected } => ("lease", Some(expected.clone())),
                            Operation::Publish { .. } => ("publish", None),
                            _ => ("push", None),
                        };
                        let record = Pending::new(
                            self.state.root(),
                            endpoint,
                            self.name.clone(),
                            self.branch.clone(),
                            self.state.tip.clone().ok_or(err(Issue::Missing))?,
                            expected,
                            kind,
                        );
                        store
                            .begin_push(common, &record)
                            .map_err(|_| Problem::Journal)?;
                        Some((store, record))
                    } else {
                        store
                            .pending(common)
                            .map_err(|_| Problem::Journal)?
                            .filter(|p| p.matches(endpoint, &self.branch))
                            .map(|p| (store, p))
                    }
                } else {
                    None
                };
                let result = self
                    .state
                    .execute(&self.name, &self.branch, op, key, c, progress);
                if let Some((store, p)) = journal
                    && ((write && !matches!(result, Err(Issue::Uncertain)))
                        || matches!(result, Ok(Outcome::Verified(_))))
                {
                    store
                        .resolve_push(common, &p)
                        .map_err(|_| Problem::Journal)?;
                }
                result.map_err(err)
            }
        }
    }
}
impl Shell {
    pub(crate) fn inspect_remotes(&mut self, cx: &mut Context<Self>) {
        let Some((_, snapshot)) = &self.repo.current else {
            return;
        };
        if let Some(c) = self.sync.reading.take() {
            c.cancel()
        }
        self.sync.generation += 1;
        let generation = self.sync.generation;
        let c = Cancel::default();
        self.sync.reading = Some(c.clone());
        let s = snapshot.clone();
        let old = self.sync.current.clone();
        self.sync.problem = None;
        let task = cx.background_spawn(async move {
            RemoteState::inspect_cached(s, &c, old.as_deref()).map(|state| {
                let pending = profile(&state)
                    .ok()
                    .and_then(|v| v.pending(state.common()).ok().flatten());
                (Arc::new(state), pending)
            })
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                if generation != s.sync.generation {
                    return;
                }
                s.sync.reading = None;
                match result {
                    Ok((state, pending)) => {
                        s.sync.current = Some(state);
                        s.sync.uncertain = pending
                    }
                    Err(e) => {
                        s.sync.problem = Some(e.message());
                        s.sync.current = None
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn active_remote(&self) -> Option<&Arc<RemoteState>> {
        let (_, snap) = self.repo.current.as_ref()?;
        self.sync
            .current
            .as_ref()
            .filter(|s| s.root() == snap.location.root)
    }
    pub fn remote_available(&self, a: Action) -> bool {
        let Some(id) = self.lib.data.active else {
            return false;
        };
        if a == Action::Cancel {
            return self.sync.running(id);
        }
        if a == Action::Refresh || a == Action::Manage {
            return self.repo.current.is_some();
        }
        let Some(s) = self.active_remote() else {
            return false;
        };
        if self.sync.running(id)
            || s.restricted
            || (s.incomplete && a.network())
            || self.sync.reading.is_some()
        {
            return false;
        }
        let attached = s.branch.is_some() && s.tip.is_some();
        match a {
            Action::Add => true,
            _ if s.remotes.is_empty() => false,
            Action::Publish => attached && s.upstream.is_none(),
            Action::Pull => attached && s.upstream.is_some(),
            Action::Push | Action::Lease | Action::Track => attached,
            _ => true,
        }
    }
    pub fn remote_action(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.lib.data.active else {
            return;
        };
        if a == Action::Manage && self.sync.running(id) {
            self.lib.message = Some(
                "Remote operation in progress. Use the toolbar to request cancellation.".into(),
            );
            cx.notify();
            return;
        }
        if a == Action::Cancel {
            if let Some(job) = self.sync.jobs.get(&id) {
                job.cancel.cancel();
                cx.notify()
            }
            return;
        }
        if a == Action::Refresh {
            self.dismiss(w, cx);
            return self.refresh(Refresh::Full, cx);
        }
        let Some(state) = self.active_remote().cloned() else {
            self.dismiss(w, cx);
            self.lib.message = Some(
                self.sync
                    .problem
                    .unwrap_or("Reading remote configuration…")
                    .into(),
            );
            cx.notify();
            return;
        };
        let name = state
            .upstream
            .as_ref()
            .map(|v| v.0.as_str())
            .and_then(|n| state.remote(n).ok())
            .or(state.remotes.first())
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let name = if a.push_url() {
            state
                .push_default
                .as_ref()
                .filter(|n| state.remote(n).is_ok())
                .cloned()
                .unwrap_or(name)
        } else {
            name
        };
        self.open(Overlay::Remotes, w, cx);
        self.sync.review = Some(Review {
            id,
            state,
            name,
            action: a,
            prune: false,
            tags: false,
            track: true,
            account: None,
        });
        self.sync.accounts = Default::default();
        self.sync.review_id += 1;
        let review_id = self.sync.review_id;
        let path = cx
            .global::<crate::Session>()
            .storage
            .as_ref()
            .map(|s| s.accounts_path());
        let task = cx.background_spawn(async move {
            let service = flux_auth::Service::new(path?);
            flux_auth::load(service.metadata_path()).ok()
        });
        cx.spawn(async move |weak, cx| {
            if let Some(accounts) = task.await {
                let _ = weak.update(cx, |s, cx| {
                    if s.sync.review_id != review_id {
                        return;
                    }
                    s.sync.accounts = accounts;
                    cx.notify()
                });
            }
        })
        .detach();
        self.remote_page(a, w, cx)
    }
    fn remote_page(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &mut self.sync.review else {
            return;
        };
        w.focus(&self.sync.focus, cx);
        r.action = a;
        r.account = None;
        r.prune = false;
        r.tags = false;
        r.track = true;
        let remote = r.state.remote(&r.name).ok();
        let mut branch = r
            .state
            .upstream
            .as_ref()
            .filter(|p| p.0 == r.name)
            .map(|p| p.1.clone())
            .or_else(|| r.state.branch.clone())
            .unwrap_or_default();
        if let Some(p) = &self.sync.uncertain
            && p.remote == r.name
            && a == Action::Verify
        {
            branch = p.branch.clone()
        }
        let mut inputs = [branch, String::new(), String::new()];
        if a == Action::Add {
            inputs[0].clear()
        }
        if matches!(a, Action::Urls | Action::Rename)
            && let Some(remote) = remote
        {
            inputs[0] = remote.name.clone();
            inputs[1] = remote.fetch.first().cloned().unwrap_or_default();
            inputs[2] = remote.push.first().cloned().unwrap_or_default()
        }
        for (field, text) in self.sync.fields.iter().zip(inputs) {
            field.update(cx, |f, cx| f.set_value(&text, w, cx))
        }
        cx.notify()
    }
    fn start_remote(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.sync.review else { return };
        let id = r.id;
        if self.lib.data.active != Some(id)
            || self.sync.running(id)
            || self
                .active_remote()
                .is_none_or(|s| s.root() != r.state.root())
        {
            return;
        }
        let [branch, url, push] = self
            .sync
            .fields
            .each_ref()
            .map(|v| v.read(cx).value().to_owned());
        if self.sync.jobs.len() >= 3 {
            self.dismiss(w, cx);
            self.lib.message = Some("Three transfers are active. Wait for one to finish.".into());
            cx.notify();
            return;
        }
        let name = r.name.clone();
        let action = r.action;
        let work = match action {
            Action::Add => Work::Config(Edit::Add {
                name: branch.clone(),
                url,
            }),
            Action::Urls => Work::Config(Edit::Urls {
                name: name.clone(),
                url,
                push: (!push.is_empty()).then_some(push),
            }),
            Action::Rename => Work::Config(Edit::Rename {
                from: name.clone(),
                to: branch.clone(),
            }),
            Action::Remove => Work::Config(Edit::Remove(name.clone())),
            Action::Track => Work::Config(Edit::Track {
                remote: name.clone(),
                branch: branch.clone(),
            }),
            Action::All => Work::All,
            Action::Fetch => Work::Network(Operation::Fetch {
                prune: r.prune,
                tags: r.tags,
            }),
            Action::Pull => Work::Network(Operation::Pull),
            Action::Push => Work::Network(Operation::Push),
            Action::Publish => Work::Network(Operation::Publish { track: r.track }),
            Action::Verify => Work::Network(Operation::Verify { push: true }),
            Action::Lease => {
                let Some(expected) = r.state.tracking(&name, &branch) else {
                    return;
                };
                Work::Network(Operation::Lease {
                    expected: expected.into(),
                })
            }
            _ => return,
        };
        let label = self
            .lib
            .data
            .entries
            .get(&id)
            .map(|e| crate::repository::display(&e.name()))
            .unwrap_or_default();
        let common = self
            .repo
            .current
            .as_ref()
            .map(|v| v.1.location.common_dir.clone());
        let req = Request {
            id,
            state: r.state.clone(),
            name: name.clone(),
            branch: branch.clone(),
            account: r.account,
            work,
        };
        let c = Cancel::default();
        self.sync.jobs.insert(
            req.id,
            Job {
                cancel: c.clone(),
                stage: Stage::Checking,
            },
        );
        self.dismiss(w, cx);
        let (tx, rx) = std::sync::mpsc::channel();
        let task = cx.background_spawn(async move {
            req.run(&c, |stage| {
                let _ = tx.send(stage);
            })
        });
        cx.spawn(async move |weak, cx| {
            loop {
                match rx.try_recv() {
                    Ok(stage) => {
                        let _ = weak.update(cx, |s, cx| {
                            if let Some(j) = s.sync.jobs.get_mut(&id) {
                                j.stage = stage;
                                cx.notify()
                            }
                        });
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    Err(_) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(35))
                            .await
                    }
                }
            }
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.sync.jobs.remove(&id);
                if result.is_ok() {
                    if matches!(action, Action::Fetch | Action::Pull) {
                        s.sync.last.insert((id, name.clone()), Instant::now());
                    }
                    if matches!(action, Action::Rename | Action::Remove)
                        && let Some(entry) = s.lib.data.entries.get_mut(&id)
                    {
                        if let Some(user) = entry.remote_accounts.remove(&name)
                            && action == Action::Rename
                        {
                            entry.remote_accounts.insert(branch.clone(), user);
                        }
                        s.persist(cx);
                    }
                }
                let summary = match result {
                    Err(e) => e.message(),
                    Ok(Outcome::Current) if !action.network() => {
                        "Local configuration updated.".into()
                    }
                    Ok(Outcome::Verified(oid)) => oid.map_or_else(
                        || "Target not advertised.".into(),
                        |v| format!("Remote tip {v}"),
                    ),
                    Ok(Outcome::Fetched(v)) => format!(
                        "Fetched · {} new · {} updated · {} rewritten · {} pruned · {} tags",
                        v.new, v.updated, v.forced, v.pruned, v.tags
                    ),
                    Ok(Outcome::Current) => "Already up to date.".into(),
                    Ok(Outcome::FastForward) => "Fast-forward complete.".into(),
                    Ok(Outcome::Published) => "Branch published.".into(),
                    Ok(Outcome::Pushed) => "Push completed.".into(),
                };
                s.lib.message = Some(format!("{label} · {} · {summary}", action.label()));
                if s.repo
                    .current
                    .as_ref()
                    .is_some_and(|v| Some(&v.1.location.common_dir) == common.as_ref())
                {
                    s.refresh(Refresh::Full, cx)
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
    use super::{Action, Overlay, Shell};
    use crate::{Session, repository::support::Fixture};
    use gpui::TestAppContext;
    #[gpui::test]
    fn remote_review_and_tab_isolation(cx: &mut TestAppContext) {
        let a = Fixture::new();
        let b = Fixture::new();
        a.write("file", "local");
        a.commit();
        a.git(&["init", "--bare", "-b", "main", "../server.git"]);
        a.git(&[
            "remote",
            "add",
            "team",
            a.root
                .parent()
                .unwrap()
                .join("server.git")
                .to_str()
                .unwrap(),
        ]);
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(flux_ui::Theme::new(false));
            cx.set_reduce_motion(true);
        });
        let (view, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| view.update(cx, |s, cx| s.open_repository(a.root.clone(), cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("f4");
        cx.update(|_, cx| {
            let s = view.read(cx);
            assert!(s.overlay == Some(Overlay::Remotes));
            assert_eq!(s.sync.review.as_ref().unwrap().name, "team");
        });
        cx.simulate_keystrokes("tab shift-tab escape");
        cx.update(|w, cx| {
            view.update(cx, |s, cx| {
                assert!(s.sync.review.is_none());
                s.remote_action(Action::Publish, w, cx);
                s.start_remote(w, cx);
                assert!(s.sync.busy());
                s.close_repository(cx);
                assert!(s.repo.current.is_some());
                s.open_repository(b.root.clone(), cx);
            })
        });
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let s = view.read(cx);
            assert_eq!(s.repo.current.as_ref().unwrap().1.location.root, b.root);
            assert!(!s.sync.busy());
            assert!(s.active_remote().unwrap().remotes.is_empty());
        });
        assert_eq!(
            a.git(&["--git-dir=../server.git", "rev-parse", "main"]),
            a.git(&["rev-parse", "HEAD"])
        );
        assert!(b.git(&["remote"]).is_empty())
    }
}

#[cfg(test)]
mod reconciliation {
    use super::{
        Arc, Cancel, Issue, Operation, Problem, RemoteState, Request, Stage, Work, profile,
    };
    #[test]
    fn restart_verification_requires_original_destination_and_branch() {
        use crate::repository::support::Fixture;
        let f = Fixture::new();
        f.write("a", "one");
        f.commit();
        f.git(&["init", "--bare", "-b", "main", "../server.git"]);
        f.git(&[
            "remote",
            "add",
            "team",
            f.root
                .parent()
                .unwrap()
                .join("server.git")
                .to_str()
                .unwrap(),
        ]);
        let c = Cancel::default();
        let request = |op, branch: &str| {
            let snap = flux_git::Repository::open(&f.root, &c)
                .unwrap()
                .snapshot(1, Default::default(), &c)
                .unwrap();
            Request {
                id: 1,
                state: Arc::new(RemoteState::inspect(snap.into(), &c).unwrap()),
                name: "team".into(),
                branch: branch.to_owned(),
                account: None,
                work: Work::Network(op),
            }
        };
        let first = request(Operation::Push, "main");
        let common = first.state.common().to_owned();
        let Ok(store) = profile(&first.state) else {
            panic!("fixture storage unavailable")
        };
        let cancel = Cancel::default();
        assert!(matches!(
            first.run(&cancel, |s| if s == Stage::Sending {
                cancel.cancel()
            }),
            Err(Problem::Engine(Issue::Uncertain))
        ));
        assert!(store.pending(&common).unwrap().is_some());
        assert!(matches!(
            request(Operation::Push, "main").run(&c, |_| {}),
            Err(Problem::Journal)
        ));
        assert!(
            request(Operation::Verify { push: true }, "different")
                .run(&c, |_| {})
                .is_ok()
        );
        assert!(store.pending(&common).unwrap().is_some());
        assert!(
            request(Operation::Verify { push: true }, "main")
                .run(&c, |_| {})
                .is_ok()
        );
        assert!(store.pending(&common).unwrap().is_none());
    }
}
