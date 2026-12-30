//! Worktree jobs own their inputs and never borrow the view from a worker.
use crate::{
    repository::display,
    shell::{Overlay, Shell},
};
use flux_core::{
    Storage,
    branches::{IssueLink, WorktreeRecord},
};
use flux_git::{Cancel, Location, worktrees::*};
use flux_ui::*;
use gpui::{prelude::*, *};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
mod views;

#[derive(Clone)]
pub enum Origin {
    At(String),
    Create,
    Step(bool),
    Branch(String),
    Issue(IssueLink, String),
    Pull(u64, String),
}
#[derive(Clone, Copy, PartialEq)]
enum Form {
    Browse,
    New,
    Existing,
    Detached,
    Move,
    Repair,
    Lock,
}
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Status,
    Register,
    Open,
    Folder,
    #[cfg(target_os = "macos")]
    Editor,
    #[cfg(target_os = "macos")]
    Terminal,
}
pub struct Panel {
    overview: std::collections::HashMap<usize, String>,
    pub writing: bool,
    job: Option<Cancel>,
    generation: u64,
    family: Option<Arc<Family>>,
    inspection: Option<Inspection>,
    review: Option<Arc<Review>>,
    pending: Option<WorktreeRecord>,
    origin: Option<Origin>,
    focus: FocusHandle,
    query: Entity<Input>,
    name: Entity<Input>,
    path: Entity<Input>,
    quick: bool,
    form: Form,
    rows: Vec<usize>,
    selected: usize,
    scroll: UniformListScrollHandle,
    message: Option<&'static str>,
}
impl Panel {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let query = cx.new(|cx| Input::new(Field::Search, "Filter branches, paths or commits", cx));
        cx.subscribe(&query, |s, _, _: &Edited, cx| {
            if s.overlay == Some(Overlay::Worktrees) && !s.trees.writing {
                s.trees.filter(cx);
                cx.notify()
            }
        })
        .detach();
        Self {
            overview: Default::default(),
            writing: false,
            job: None,
            generation: 0,
            family: None,
            inspection: None,
            review: None,
            pending: None,
            origin: None,
            focus: cx.focus_handle(),
            query,
            name: cx.new(|cx| Input::new(Field::Single, "Branch name", cx)),
            path: cx.new(|cx| Input::new(Field::Single, "Absolute path to a new directory", cx)),
            quick: false,
            form: Form::Browse,
            rows: vec![],
            selected: 0,
            scroll: Default::default(),
            message: None,
        }
    }
    pub fn close(&mut self, cx: &App) {
        self.cancel();
        let old = (
            self.family.take(),
            self.review.take(),
            self.inspection.take(),
        );
        cx.background_spawn(async move { drop(old) }).detach();
        self.origin = None;
        self.rows.clear();
        self.overview.clear();
    }
    fn cancel(&mut self) {
        self.generation += 1;
        if let Some(c) = self.job.take() {
            c.cancel()
        }
    }
    fn current(&self) -> Option<&Member> {
        self.family
            .as_ref()?
            .entries()
            .get(*self.rows.get(self.selected)?)
    }
    fn filter(&mut self, cx: &App) {
        self.selected = 0;
        self.inspection = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let q = self.query.read(cx).value().to_lowercase();
        self.rows.clear();
        if let Some(g) = &self.family {
            self.rows.extend(
                g.entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        q.is_empty()
                            || m.root.to_string_lossy().to_lowercase().contains(&q)
                            || m.branch
                                .as_ref()
                                .is_some_and(|s| s.to_lowercase().contains(&q))
                            || m.head.as_ref().is_some_and(|s| s.contains(&q))
                    })
                    .map(|(i, _)| i),
            )
        }
    }
}
type Outcome = std::result::Result<Done, &'static str>;
enum Done {
    Scanned(std::collections::HashMap<usize, String>),
    Listed(Arc<Family>, Option<WorktreeRecord>),
    Checked(PathBuf, Box<Inspection>, Use),
    Prepared(Arc<Review>),
    Changed(Option<Location>, Arc<Review>),
    Resolved,
}
const JOURNAL: &str =
    "Cannot verify the operation record. Check profile storage and refresh before continuing.";
fn describe(r: &Review) -> (&'static str, Option<String>, String) {
    if let Intent::Add { source, commit, .. } = r.action() {
        return (
            match source {
                Source::New(_) => "Create branch and worktree",
                Source::Existing(_) => "Check out branch",
                Source::Detached => "Create detached worktree",
            },
            match source {
                Source::New(n) | Source::Existing(n) => Some(format!("refs/heads/{n}")),
                Source::Detached => None,
            },
            commit.clone(),
        );
    }
    (
        match r.action() {
            Intent::Lock(_) => "Lock",
            Intent::Unlock => "Unlock",
            Intent::Move(_) => "Move",
            Intent::Repair(_) => "Repair administrative link",
            _ => "Remove",
        },
        r.target().branch.clone(),
        r.target().head.clone().unwrap_or_default(),
    )
}
fn relocation(r: &Review) -> bool {
    matches!(
        r.action(),
        Intent::Move(_) | Intent::Remove | Intent::Repair(_)
    )
}
// Earlier checkpoint formats hash the file path and cannot always be attributed
// to a checkout without reopening the original conflict.
fn checkpoints(store: Option<&Storage>) -> std::result::Result<(), &'static str> {
    let root = store.ok_or(JOURNAL)?.recovery_dir();
    for name in ["resolution-v1", "rebase-v1"] {
        let p = root.with_file_name(name);
        match p.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Ok(m) if m.is_dir() && p.read_dir().map_err(|_| JOURNAL)?.next().is_none() => continue,
            _ => {
                return Err(
                    "Resolve saved conflict or rebase checkpoints in this profile before moving or removing a worktree.",
                );
            }
        }
    }
    Ok(())
}
fn apply(
    store: &Storage,
    g: &Family,
    r: Arc<Review>,
    link: Option<IssueLink>,
    c: Cancel,
) -> Outcome {
    if relocation(&r) {
        checkpoints(Some(store))?;
    }
    let common = g.id().0;
    let _lock = store.publication_lock(&common).map_err(|_| JOURNAL)?;
    let (action, branch, head) = describe(&r);
    let record = WorktreeRecord {
        source: r.target().root.clone(),
        destination: r.destination().into(),
        action: action.into(),
        branch,
        head,
        started: std::time::SystemTime::now(),
    };
    store
        .begin_worktree(&common, &record)
        .map_err(|_| JOURNAL)?;
    let result = g.apply(&r, &c);
    if matches!(result, Err(Issue::Unknown)) {
        return Err(Issue::Unknown.message());
    }
    if result.is_ok()
        && let Intent::Add {
            source: Source::New(_),
            ..
        } = r.action()
        && let Some(name) = &record.branch
    {
        // A deleted branch name may have belonged to an unrelated issue.
        let mut org = store.organization(&common).map_err(|_| JOURNAL)?;
        let previous = org.issues.remove(name);
        if previous.is_some() || link.is_some() {
            if let Some(link) = link {
                org.issues.insert(name.clone(), link);
            }
            store
                .save_organization(&common, &org)
                .map_err(|_| JOURNAL)?;
        }
    }
    store
        .resolve_worktree(&common, &record)
        .map_err(|_| JOURNAL)?;
    Ok(Done::Changed(result.map_err(Issue::message)?, r))
}
impl Shell {
    pub fn worktrees(
        &mut self,
        quick: bool,
        origin: Option<Origin>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.trees.writing
            || self.branches.writing
            || self.review.writing()
            || self.sync.busy()
            || self.lib.opening
        {
            return;
        }
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let store = self.lib.store.clone();
        self.open(Overlay::Worktrees, w, cx);
        let p = &mut self.trees;
        p.overview.clear();
        p.quick = quick;
        p.origin = origin;
        p.form = Form::Browse;
        p.family = None;
        p.review = None;
        p.inspection = None;
        p.pending = None;
        p.query.update(cx, |q, cx| q.clear(w, cx));
        w.focus(&p.query.focus_handle(cx), cx);
        self.tree_job(
            false,
            move |c| {
                let g = Family::discover(snap, &c).map_err(Issue::message)?;
                let pending = store
                    .as_ref()
                    .map(|s| s.pending_worktree(&g.id().0))
                    .transpose()
                    .map_err(|_| JOURNAL)?
                    .flatten();
                Ok(Done::Listed(Arc::new(g), pending))
            },
            w,
            cx,
        )
    }
    fn tree_job(
        &mut self,
        write: bool,
        f: impl FnOnce(Cancel) -> Outcome + Send + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &mut self.trees;
        if p.writing {
            return;
        }
        p.cancel();
        p.message = None;
        p.writing = write;
        let c = Cancel::default();
        p.job = Some(c.clone());
        let generation = p.generation;
        let job = cx.background_spawn(async move { f(c) });
        cx.spawn_in(w, async move |weak, cx| {
            let result = job.await;
            let _ = weak.update_in(cx, |s, w, cx| {
                let p = &mut s.trees;
                if p.generation != generation {
                    return;
                }
                p.writing = false;
                p.job = None;
                cx.notify();
                if s.overlay != Some(Overlay::Worktrees) {
                    return;
                }
                if let Some(g) = p.family.as_ref()
                    && !write
                    && !s
                        .repo
                        .current
                        .as_ref()
                        .is_some_and(|(_, snap)| g.matches(snap))
                {
                    p.message = Some("Checkout changed. Refresh.");
                    return;
                }
                match result {
                    Err(e) => {
                        p.message = Some(e);
                        if write {
                            p.review = None;
                            p.family = None;
                            s.refresh(flux_git::Refresh::Full, cx)
                        }
                    }
                    Ok(Done::Listed(g, pending)) => {
                        if !s
                            .repo
                            .current
                            .as_ref()
                            .is_some_and(|(_, snap)| g.matches(snap))
                        {
                            p.message = Some("Refresh worktrees.");
                            return;
                        }
                        p.family = Some(g.clone());
                        p.pending = pending;
                        p.filter(cx);
                        let path = match &p.origin {
                            Some(Origin::Branch(branch)) => g
                                .entries()
                                .iter()
                                .find(|m| m.branch.as_ref() == Some(branch))
                                .map(|v| v.root.as_path())
                                .unwrap_or(g.active()),
                            _ => g.active(),
                        };
                        p.selected = p
                            .rows
                            .iter()
                            .position(|i| g.entries()[*i].root == path)
                            .unwrap_or_default();
                        p.scroll.scroll_to_item(p.selected, ScrollStrategy::Nearest);
                        if p.pending.is_some() {
                            p.quick = false;
                            p.origin = None
                        }
                        match p.origin {
                            Some(Origin::Step(back)) if p.rows.len() > 1 => {
                                p.selected = if back {
                                    (p.selected + p.rows.len() - 1) % p.rows.len()
                                } else {
                                    (p.selected + 1) % p.rows.len()
                                };
                                p.scroll.scroll_to_item(p.selected, ScrollStrategy::Nearest);
                                s.check_tree(Use::Open, w, cx)
                            }
                            Some(Origin::Step(_)) => {
                                p.message = Some("This family has only one checkout.")
                            }
                            Some(Origin::Create | Origin::At(_) | Origin::Issue(..)) => {
                                s.tree_form(Form::New, w, cx)
                            }
                            Some(Origin::Pull(..)) => s.tree_form(Form::Detached, w, cx),
                            _ if !p.quick => s.check_tree(Use::Status, w, cx),
                            _ => (),
                        }
                    }
                    Ok(Done::Checked(path, i, usage)) => {
                        if p.current().is_none_or(|m| m.root != path) {
                            return;
                        }
                        let loc = &i.location;
                        if matches!(usage, Use::Open | Use::Register) {
                            if s.lib
                                .data
                                .register_worktree(&loc.root, &loc.git_dir, &loc.common_dir)
                                .is_none()
                            {
                                p.message = Some("Library identity collision. Check both paths.");
                                return;
                            }
                            if let Some((&id, _)) = s
                                .lib
                                .data
                                .entries
                                .iter()
                                .find(|(_, e)| e.identity == loc.git_dir)
                            {
                                s.lib.missing.remove(&id);
                            }
                            p.inspection = Some(*i);
                            p.message = Some("Registered in library.");
                            s.persist(cx);
                            if usage == Use::Open {
                                s.dismiss(w, cx);
                                s.open_many(vec![path], cx)
                            }
                        } else {
                            if usage == Use::Folder {
                                cx.open_with_system(&path)
                            }
                            p.inspection = Some(*i)
                        }
                    }
                    Ok(Done::Scanned(status)) => {
                        p.overview = status;
                        p.message = Some(
                            "Snapshot of up to 24 matches. Inspect a row for current details.",
                        );
                    }
                    Ok(Done::Prepared(r)) => {
                        p.review = Some(r);
                        w.focus(&p.focus, cx)
                    }
                    Ok(Done::Resolved) => s.worktrees(false, None, w, cx),
                    Ok(Done::Changed(location, r)) => {
                        let open = s.lib.data.open_created_worktree
                            && matches!(r.action(), Intent::Add { .. });
                        if let Some(id) = s
                            .lib
                            .data
                            .entries
                            .iter()
                            .find(|(_, e)| e.identity == r.inspection().location.git_dir)
                            .map(|(&id, _)| id)
                        {
                            s.repo.discard(id, cx);
                            if r.action() == &Intent::Remove {
                                s.lib.data.remove(id);
                                s.lib.missing.remove(&id);
                                s.review.forget(id);
                                if s.lib.closed == Some(id) {
                                    s.lib.closed = None
                                }
                            }
                        }
                        if let Some(loc) = location
                            && matches!(
                                r.action(),
                                Intent::Add { .. } | Intent::Move(_) | Intent::Repair(_)
                            )
                            && s.lib
                                .data
                                .register_worktree(&loc.root, &loc.git_dir, &loc.common_dir)
                                .is_none()
                        {
                            s.lib.message = Some("Git changed. Check the library.".into())
                        }
                        s.persist(cx);
                        s.branches.invalidate();
                        s.refresh(flux_git::Refresh::Full, cx);
                        if open {
                            s.dismiss(w, cx);
                            s.open_many(vec![r.destination().into()], cx)
                        } else {
                            s.worktrees(false, None, w, cx)
                        }
                    }
                }
            });
        })
        .detach();
        cx.notify()
    }
    fn scan_trees(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.trees;
        let Some(g) = p.family.clone() else { return };
        let rows = p.rows.iter().copied().take(24).collect::<Vec<_>>();
        self.tree_job(
            false,
            move |c| {
                let mut status = std::collections::HashMap::new();
                for index in rows {
                    c.check().map_err(|_| "Scan cancelled.")?;
                    let m = &g.entries()[index];
                    let label = match g.inspect(&m.root, &c) {
                        Err(_) => "Unavailable".to_owned(),
                        Ok(i) => {
                            let v = i.summary;
                            if let Some(op) = i.operation {
                                format!("{op:?}")
                            } else if v.conflicts > 0 {
                                format!("{} conflicts", v.conflicts)
                            } else if v.clean() {
                                "Clean".into()
                            } else {
                                format!("{} staged · {} local", v.staged, v.unstaged + v.untracked)
                            }
                        }
                    };
                    status.insert(index, label);
                }
                g.recheck(&c).map_err(Issue::message)?;
                Ok(Done::Scanned(status))
            },
            w,
            cx,
        )
    }
    fn check_tree(&mut self, usage: Use, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.trees;
        let (Some(g), Some(m)) = (p.family.clone(), p.current()) else {
            return;
        };
        let path = m.root.clone();
        if let Some(index) = p.rows.get(p.selected) {
            p.overview.remove(index);
        }
        p.inspection = None;
        self.tree_job(
            false,
            move |c| {
                g.recheck(&c).map_err(Issue::message)?;
                let i = g
                    .inspect(&path, &c)
                    .map_err(|_| "Verify checkout storage and administrative links.")?;
                c.check().map_err(|_| "Cancelled.")?;
                #[cfg(target_os = "macos")]
                if matches!(usage, Use::Editor | Use::Terminal) {
                    let app = if usage == Use::Editor {
                        "/Applications/Zed.app"
                    } else {
                        "/System/Applications/Utilities/Terminal.app"
                    };
                    let available = Path::new(app).is_dir();
                    if !available
                        || !std::process::Command::new("/usr/bin/open")
                            .arg("-a")
                            .arg(app)
                            .arg("--")
                            .arg(&path)
                            .status()
                            .is_ok_and(|s| s.success())
                    {
                        return Err("Application unavailable or launch declined.");
                    }
                }
                Ok(Done::Checked(path, Box::new(i), usage))
            },
            w,
            cx,
        )
    }
    fn tree_form(&mut self, form: Form, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.trees;
        if p.writing {
            return;
        }
        p.cancel();
        let Some(g) = &p.family else { return };
        let (name, suffix) = match &p.origin {
            Some(Origin::Issue(k, n)) => (n.as_str(), format!("issue-{}", k.number)),
            Some(Origin::Pull(n, _)) => ("", format!("pr-{n}")),
            _ => (
                "",
                if form == Form::Move { "moved" } else { "topic" }.into(),
            ),
        };
        let root = g.active();
        let suggested = root.with_file_name(format!(
            "{}-{suffix}",
            root.file_name().unwrap_or_default().to_string_lossy()
        ));
        p.form = form;
        p.message = None;
        p.review = None;
        p.name.update(cx, |v, cx| v.set_value(name, w, cx));
        p.path.update(cx, |v, cx| {
            v.set_value(
                if form == Form::Repair {
                    ""
                } else {
                    suggested.to_str().unwrap_or_default()
                },
                w,
                cx,
            )
        });
        w.focus(
            &if matches!(form, Form::Move | Form::Detached | Form::Repair) {
                p.path.focus_handle(cx)
            } else {
                p.name.focus_handle(cx)
            },
            cx,
        );
        cx.notify()
    }
    fn tree_prepare(&mut self, direct: Option<Intent>, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.trees;
        let (Some(g), Some(m), Some((_, snap))) =
            (p.family.clone(), p.current(), &self.repo.current)
        else {
            return;
        };
        let mut path = m.root.clone();
        let name = p.name.read(cx).value().to_owned();
        let destination = PathBuf::from(p.path.read(cx).value());
        let request = if let Some(a) = direct {
            a
        } else {
            match p.form {
                Form::Lock => Intent::Lock(name),
                Form::Move => Intent::Move(destination),
                Form::Repair => Intent::Repair(destination),
                _ => {
                    path = g.active().into();
                    let commit = match &p.origin {
                        Some(Origin::Pull(_, sha) | Origin::At(sha)) => Some(sha.clone()),
                        Some(Origin::Issue(i, _)) => Some(i.original.clone()),
                        _ if p.form == Form::Existing => {
                            let key = format!("refs/heads/{name}");
                            snap.metadata
                                .references
                                .iter()
                                .find(|r| r.name == key.as_bytes())
                                .map(|r| r.target.0.clone())
                        }
                        _ => snap.metadata.head.commit().map(|v| v.id.0.clone()),
                    };
                    let Some(commit) = commit else {
                        p.message = Some("Select an existing local branch or a committed HEAD.");
                        cx.notify();
                        return;
                    };
                    let source = match p.form {
                        Form::Existing => Source::Existing(name),
                        Form::New => Source::New(name),
                        _ => Source::Detached,
                    };
                    Intent::Add {
                        destination,
                        source,
                        commit,
                    }
                }
            }
        };
        if matches!(request, Intent::Add { .. } | Intent::Move(_))
            && self
                .lib
                .data
                .entries
                .values()
                .any(|e| Path::new(&e.root) == Path::new(p.path.read(cx).value()))
        {
            p.message = Some("Destination already in the library.");
            cx.notify();
            return;
        }
        let drafts = self.lib.drafts.clone();
        let open = self
            .lib
            .data
            .tabs
            .iter()
            .filter_map(|id| self.lib.data.entries.get(id))
            .map(|e| (e.identity.clone(), e.root.clone()))
            .collect::<Vec<_>>();
        let unsaved = self.history.has_unsaved_work(cx);
        let store = self.lib.store.clone();
        self.tree_job(
            false,
            move |c| {
                let r = g.prepare(&path, request, &c).map_err(Issue::message)?;
                if relocation(&r) {
                    checkpoints(store.as_deref())?;
                    if unsaved {
                        return Err("Resolve unsaved merge or rewrite drafts first.");
                    }
                    let id = &r.inspection().location.git_dir;
                    if drafts.is_none_or(|d| d.get(id).is_some())
                        || open.iter().any(|(git, root)| git == id || root == &path)
                    {
                        return Err("Close the target tab and resolve its saved draft first.");
                    }
                }
                Ok(Done::Prepared(Arc::new(r)))
            },
            w,
            cx,
        )
    }
    fn tree_confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.trees;
        let (Some(store), Some(g)) = (self.lib.store.clone(), p.family.clone()) else {
            return;
        };
        if let Some(r) = p.pending.clone() {
            return self.tree_job(
                true,
                move |c| {
                    let common = g.id().0;
                    let _lock = store.publication_lock(&common).map_err(|_| JOURNAL)?;
                    g.recheck(&c).map_err(Issue::message)?;
                    store.resolve_worktree(&common, &r).map_err(|_| JOURNAL)?;
                    Ok(Done::Resolved)
                },
                w,
                cx,
            );
        }
        let Some(r) = p.review.clone() else { return };
        if !self
            .repo
            .current
            .as_ref()
            .is_some_and(|(_, snap)| g.matches(snap))
            || self.lib.opening
            || self.branches.writing
            || self.review.writing()
            || self.sync.busy()
        {
            self.trees.message = Some("Repository busy or changed. Refresh before continuing.");
            cx.notify();
            return;
        }
        let link = if let Some(Origin::Issue(link, _)) = &p.origin {
            Some(link.clone())
        } else {
            None
        };
        self.tree_job(true, move |c| apply(&store, &g, r, link, c), w, cx)
    }
    pub fn tree_key(
        &mut self,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = &mut self.trees;
        if key == "tab" {
            if shift {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
            if !p.focus.contains_focused(w, cx) {
                w.focus(&p.focus, cx);
                w.focus_next(cx)
            }
            return true;
        }
        if p.writing
            || p.review.is_some()
            || p.form != Form::Browse
            || !p.query.focus_handle(cx).is_focused(w)
        {
            return false;
        }
        match key {
            "up" | "down" if !p.rows.is_empty() => {
                p.selected = if key == "up" {
                    p.selected.checked_sub(1).unwrap_or(p.rows.len() - 1)
                } else {
                    (p.selected + 1) % p.rows.len()
                };
                p.inspection = None;
                p.scroll.scroll_to_item(p.selected, ScrollStrategy::Nearest);
                cx.notify()
            }
            "enter" => {
                let quick = p.quick;
                self.check_tree(if quick { Use::Open } else { Use::Status }, w, cx)
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, Intent, Shell, Storage, Theme};
    use crate::{Session, repository::support::Fixture};
    use gpui::{TestAppContext, px, size};
    #[gpui::test]
    fn issue_and_pull_context_create_local_checkouts(cx: &mut TestAppContext) {
        use super::{IssueLink, Origin};
        let f = Fixture::new();
        f.write("file", "one");
        f.commit();
        let id = String::from_utf8(f.git(&["rev-parse", "HEAD"]))
            .unwrap()
            .trim()
            .to_string();
        let store = Arc::new(Storage::isolated(f.root.with_file_name("profile")));
        let _guard = store.lock_profile().unwrap();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| {
            v.update(cx, |s, cx| {
                s.lib.store = Some(store.clone());
                s.open_repository(f.root.clone(), cx)
            })
        });
        cx.run_until_parked();
        let issue = IssueLink {
            account: 1,
            repository: 2,
            number: 3,
            node: "fixture".into(),
            original: id.clone(),
        };
        for origin in [
            Origin::Issue(issue, "issue-3".into()),
            Origin::Pull(4, id.clone()),
        ] {
            cx.update(|w, cx| v.update(cx, |s, cx| s.worktrees(false, Some(origin), w, cx)));
            cx.run_until_parked();
            cx.update(|w, cx| v.update(cx, |s, cx| s.tree_prepare(None, w, cx)));
            cx.run_until_parked();
            cx.update(|w, cx| {
                v.update(cx, |s, cx| {
                    assert!(s.trees.review.is_some(), "{:?}", s.trees.message);
                    s.tree_confirm(w, cx)
                })
            });
            cx.run_until_parked();
        }
        let common = f.root.join(".git");
        assert_eq!(
            store.organization(&common).unwrap().issues["refs/heads/issue-3"].number,
            3
        );
        assert!(store.pending_worktree(&common).unwrap().is_none());
        assert_eq!(f.git(&["branch", "--show-current"]), b"main\n");
        assert_eq!(
            f.git(&["-C", "../Flux Example-pr-4", "branch", "--show-current"]),
            b""
        );
        assert_eq!(
            f.git(&["-C", "../Flux Example-pr-4", "rev-parse", "HEAD"]),
            format!("{id}\n").as_bytes()
        );
    }
    #[gpui::test]
    fn worktree_switch_and_review(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("tracked", "first");
        f.commit();
        let other = f.root.with_file_name("side");
        f.git(&["worktree", "add", "-qb", "side", other.to_str().unwrap()]);
        let store = Arc::new(Storage::isolated(f.root.with_file_name("profile")));
        let _guard = store.lock_profile().unwrap();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.simulate_resize(size(px(840.), px(600.)));
        cx.update(|_, cx| {
            v.update(cx, |s, cx| {
                s.lib.store = Some(store.clone());
                s.lib.drafts = Some(Arc::new(store.load_drafts().unwrap()));
                s.open_repository(f.root.clone(), cx)
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("shift-f11");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(v.read(cx).trees.rows.len(), 2));
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        cx.update(|w, cx| {
            v.update(cx, |s, cx| {
                let id = &s.trees.inspection.as_ref().unwrap().location.git_dir;
                Arc::make_mut(s.lib.drafts.as_mut().unwrap()).set(id, "unpublished", "");
                s.tree_prepare(Some(Intent::Remove), w, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let p = &v.read(cx).trees;
            assert!(p.review.is_none());
            assert!(p.message.unwrap().contains("draft"));
            cx.set_global(Theme::new(false))
        });
        cx.simulate_keystrokes("escape f11");
        cx.run_until_parked();
        cx.simulate_keystrokes("s i d e enter");
        cx.run_until_parked();
        cx.update(|w, cx| {
            v.update(cx, |s, cx| {
                assert_eq!(s.repo.current.as_ref().unwrap().1.location.root, other);
                assert_eq!(s.lib.data.tabs.len(), 2);
                s.worktrees(false, None, w, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            v.update(cx, |s, cx| {
                s.tree_prepare(Some(Intent::Lock("offline".into())), w, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            v.update(cx, |s, cx| {
                assert!(s.trees.review.is_some());
                s.tree_confirm(w, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let p = &v.read(cx).trees;
            assert_eq!(p.current().unwrap().lock.as_deref(), Some("offline"));
            assert!(p.pending.is_none())
        });
    }
}
