//! Branch picker, review and background job routing.
use crate::{
    repository::display,
    shell::{Overlay, Shell},
};
use flux_core::{Storage, branches::Organization};
use flux_git::{
    Cancel, Refresh,
    branches::{Catalog, Comparison, Edit, Entry, Filter, Issue, Plan, Strategy},
};
use flux_ui::*;
use gpui::{prelude::*, *};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quick,
    Manage,
    Create,
    Switch,
    Detach,
    Rename,
    Delete,
    Favorite,
    Compare,
    Merge,
    Copy,
}
use self::Action::*;
pub struct Panel {
    pub writing: bool,
    pub stop: Option<(std::path::PathBuf, Cancel)>,
    catalog: Option<Arc<Catalog>>,
    org: Organization,
    rows: Vec<usize>,
    selected: usize,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    query: Entity<Input>,
    name: Entity<Input>,
    message: Entity<Input>,
    commit: Entity<Input>,
    historical: Option<String>,
    issue: Option<(flux_core::branches::IssueLink, String, String)>,
    page: Action,
    filter: usize,
    switch: bool,
    track: bool,
    relative: bool,
    base: Option<String>,
    deletion: Option<bool>,
    plan: Option<Arc<Plan>>,
    comparison: Option<Arc<Comparison>>,
    error: Option<&'static str>,
    job: Option<Cancel>,
    generation: u64,
    compare_target: Option<(String, String)>,
    after_load: Option<Action>,
}
const FILTERS: [(&str, Filter); 9] = [
    ("All", Filter::All),
    ("Local", Filter::Local),
    ("Remote", Filter::Remote),
    ("Favorites", Filter::All),
    ("Recent", Filter::All),
    ("Tracking", Filter::Tracking),
    ("No upstream", Filter::Untracked),
    ("In use", Filter::Occupied),
    ("Tags", Filter::Tags),
];
impl Panel {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let query = cx.new(|cx| Input::new(Field::Search, "Search names, upstream or subject", cx));
        cx.subscribe(&query, |s, _, _: &Edited, cx| {
            s.branches.filter(cx);
            cx.notify()
        })
        .detach();
        let name = cx.new(|cx| Input::new(Field::Single, "New branch name", cx));
        let commit = cx.new(|cx| Input::new(Field::Single, "Optional full commit ID", cx));
        for input in [&name, &commit] {
            cx.subscribe(input, |s, _, _: &Edited, cx| {
                s.branches.error = None;
                cx.notify()
            })
            .detach()
        }
        Self {
            writing: false,
            stop: None,
            catalog: None,
            org: Default::default(),
            rows: vec![],
            selected: 0,
            scroll: Default::default(),
            focus: cx.focus_handle(),
            query,
            name,
            message: cx.new(|cx| Input::new(Field::Multi, "Merge message", cx)),
            commit,
            page: Quick,
            filter: 0,
            switch: false,
            track: false,
            relative: false,
            base: None,
            deletion: None,
            plan: None,
            comparison: None,
            error: None,
            job: None,
            generation: 0,
            historical: None,
            issue: None,
            compare_target: None,
            after_load: None,
        }
    }
    fn entry(&self) -> Option<&Entry> {
        self.catalog
            .as_ref()?
            .entries()
            .get(*self.rows.get(self.selected)?)
    }
    fn filter(&mut self, cx: &App) {
        let Some(b) = &self.catalog else { return };
        let q = self.query.read(cx).value();
        let o = &self.org;
        self.rows = b.search(q, FILTERS[self.filter].1);
        let recent = |r: &String| o.recent.iter().position(|s| s == r);
        self.rows.retain(|i| {
            let e = &b.entries()[*i];
            match self.filter {
                3 => o.favorites.contains(&e.reference),
                4 => recent(&e.reference).is_some(),
                _ => true,
            }
        });
        if q.is_empty() && !o.grouped {
            self.rows.sort_by_key(|i| {
                let e = &b.entries()[*i];
                (
                    !e.current,
                    !o.favorites.contains(&e.reference),
                    recent(&e.reference).unwrap_or(99),
                    !e.local(),
                )
            })
        }
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    pub fn cancel(&mut self) {
        self.generation += 1;
        if let Some(c) = self.job.take() {
            c.cancel()
        }
        self.after_load = None;
    }
    pub fn unchanged(&self, s: &flux_git::Snapshot) -> bool {
        self.catalog.as_ref().is_some_and(|b| b.matches(s))
    }
    pub fn invalidate(&mut self) {
        self.cancel();
        self.catalog = None;
        self.rows.clear();
        self.base = None;
        self.comparison = None;
        self.plan = None;
        self.error = Some("Repository changed. Refresh branches to continue.");
    }
}
enum Loaded {
    Catalog(Arc<Catalog>, Organization),
    Preview(Arc<Plan>),
    Deletion(bool),
    Comparison(Comparison),
}
fn store(b: &Catalog) -> std::io::Result<Storage> {
    if cfg!(test) {
        Ok(Storage::isolated(
            b.snapshot().location.common_dir.join("qa-profile"),
        ))
    } else {
        Storage::discover()
    }
}
impl Shell {
    pub(crate) fn issue_head(&self, account: u64, repository: u64, node: &str) -> Option<String> {
        let (_, snap) = self.repo.current.as_ref()?;
        let catalog = self.branches.catalog.as_ref().filter(|b| b.matches(snap))?;
        let mut heads = self
            .branches
            .org
            .issues
            .iter()
            .filter_map(|(reference, link)| {
                if link.account != account || link.repository != repository || link.node != node {
                    return None;
                }
                catalog
                    .get(reference)?
                    .reference
                    .strip_prefix("refs/heads/")
            });
        let head = heads.next()?;
        heads.next().is_none().then(|| head.to_owned())
    }
    pub(crate) fn issue_branch(
        &mut self,
        link: flux_core::branches::IssueLink,
        title: String,
        name: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.branch_at(Create, link.original.clone(), w, cx);
        if self.overlay == Some(Overlay::Branches) {
            self.branches.issue = Some((link, title, name.clone()));
            self.branches
                .name
                .update(cx, |v, cx| v.set_value(&name, w, cx));
        }
    }
    pub fn branch_at(&mut self, a: Action, id: String, w: &mut Window, cx: &mut Context<Self>) {
        self.branches(a, w, cx);
        if self.overlay != Some(Overlay::Branches) {
            return;
        }
        if self.branches.after_load.is_some() {
            self.branches.historical = Some(id)
        } else {
            self.apply_historical(id, w, cx)
        }
    }
    fn apply_historical(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.branches;
        p.track = false;
        p.commit.update(cx, |v, cx| v.set_value(&id, w, cx));
        let suggestion = p.issue.as_ref().map_or("", |(_, _, n)| n.as_str());
        p.name.update(cx, |v, cx| v.set_value(suggestion, w, cx));
    }
    pub fn stack_comparison(
        &mut self,
        base: String,
        reference: String,
        tip: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compare_worktree(reference, tip, w, cx);
        self.branches.base = Some(base);
    }
    pub fn compare_worktree(
        &mut self,
        reference: String,
        expected: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.branches.invalidate();
        self.branches(Manage, w, cx);
        self.branches.compare_target = Some((reference, expected));
    }
    pub fn branches(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        if self.branches.writing || self.review.writing() {
            self.lib.message = Some("Wait for the current edit to finish.".into());
            cx.notify();
            return;
        }
        if self
            .branches
            .catalog
            .as_ref()
            .is_some_and(|b| !b.matches(snap))
        {
            self.branches.invalidate()
        }
        self.open(Overlay::Branches, w, cx);
        let p = &mut self.branches;
        p.query.update(cx, |v, cx| v.clear(w, cx));
        p.commit.update(cx, |v, cx| v.clear(w, cx));
        p.filter = 0;
        p.compare_target = None;
        p.historical = None;
        p.issue = None;
        p.page = if a == Quick { Quick } else { Manage };
        p.error = None;
        p.base = None;
        p.relative = false;
        p.filter(cx);
        p.plan = None;
        p.comparison = None;
        w.focus(&p.query.focus_handle(cx), cx);
        if p.catalog.is_none() {
            p.after_load = Some(a);
            self.load_branches(None, w, cx)
        } else if !matches!(a, Quick | Manage) {
            self.branch_command(a, w, cx)
        }
    }
    fn load_branches(&mut self, read: Option<Action>, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        let snap = snap.clone();
        let p = &mut self.branches;
        let c = Cancel::default();
        if let Some(old) = p.job.replace(c.clone()) {
            old.cancel()
        }
        p.error = None;
        p.generation += 1;
        let generation = p.generation;
        let b = p.catalog.clone();
        let source = p.entry().map(|v| v.reference.clone());
        let base = p.base.clone();
        let relative = p.relative;
        let task = cx.background_spawn(async move {
            let result = match read {
                None => {
                    let cat = Arc::new(Catalog::inspect(snap, &c)?);
                    let mut org = store(&cat)?.organization(&cat.snapshot().location.common_dir)?;
                    org.select_worktree(&cat.snapshot().location.git_dir);
                    Loaded::Catalog(cat, org)
                }
                Some(action) => {
                    let b = b.ok_or(Issue::Missing)?;
                    let source = source.ok_or(Issue::Missing)?;
                    if action == Delete {
                        let head = b.head().filter(|e| e.local()).ok_or(Issue::Missing)?;
                        Loaded::Deletion(b.relation(&head.reference, &source, &c)?.only_right == 0)
                    } else if action == Merge {
                        Loaded::Preview(Arc::new(b.preview(&source, &c)?))
                    } else {
                        let from = base
                            .or_else(|| b.head().map(|v| v.reference.clone()))
                            .ok_or(Issue::Missing)?;
                        Loaded::Comparison(b.compare(&from, &source, relative, &c)?)
                    }
                }
            };
            Ok::<_, Issue>(result)
        });
        cx.spawn_in(w, async move |weak, cx| {
            let result = task.await;
            let _ = weak.update_in(cx, |s, w, cx| {
                let p = &mut s.branches;
                if p.generation != generation {
                    return;
                }
                p.job = None;
                match result {
                    Ok(Loaded::Catalog(b, o)) => {
                        p.catalog = Some(b);
                        p.org = o;
                        p.filter(cx);
                        if let Some((reference, expected)) = p.compare_target.take() {
                            if let Some(index) = p.rows.iter().position(|&i| {
                                p.catalog.as_ref().is_some_and(|cat| {
                                    cat.entries()[i].reference == reference
                                        && cat.entries()[i].tip == expected
                                })
                            }) {
                                p.selected = index;
                                s.branch_page(Compare, w, cx)
                            } else {
                                p.error = Some("Branch changed. Refresh worktrees.")
                            }
                        } else if let Some(a) = p.after_load.take()
                            && !matches!(a, Manage | Quick)
                        {
                            let id = p.historical.take();
                            s.branch_command(a, w, cx);
                            if let Some(id) = id {
                                s.apply_historical(id, w, cx)
                            }
                        }
                    }
                    Ok(Loaded::Comparison(v)) => p.comparison = Some(Arc::new(v)),
                    Ok(Loaded::Deletion(v)) => p.deletion = Some(v),
                    Ok(Loaded::Preview(v)) => p.plan = Some(v),
                    Err(e) => p.error = Some(e.message()),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    pub fn branch_key(
        &mut self,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = &mut self.branches;
        match key {
            "tab" => {
                if shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
                if !p.focus.contains_focused(w, cx) {
                    w.focus(&p.focus, cx);
                    w.focus_next(cx)
                }
            }
            "up" | "down" if p.query.focus_handle(cx).is_focused(w) && !p.rows.is_empty() => {
                p.selected = if key == "up" {
                    (p.selected + p.rows.len() - 1) % p.rows.len()
                } else {
                    (p.selected + 1) % p.rows.len()
                };
                p.scroll.scroll_to_item(p.selected, ScrollStrategy::Nearest)
            }
            "enter" if p.query.focus_handle(cx).is_focused(w) => self.choose_branch(w, cx),
            _ => return false,
        }
        cx.notify();
        true
    }
    fn branch_command(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.branches;
        if let Some(b) = &p.catalog {
            let choose_other = matches!(a, Compare | Merge);
            if let Some(i) = p
                .rows
                .iter()
                .position(|i| b.entries()[*i].current != choose_other)
            {
                p.selected = i;
                p.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
            } else {
                p.error = Some("No eligible reference. Select a branch first.");
                cx.notify();
                return;
            }
        }
        self.branch_page(a, w, cx)
    }
    fn commit_page(&mut self, offset: usize, cx: &mut Context<Self>) {
        let p = &mut self.branches;
        if p.job.is_some() {
            return;
        }
        let Some(v) = p.comparison.clone() else {
            return;
        };
        let c = Cancel::default();
        p.job = Some(c.clone());
        p.generation += 1;
        let generation = p.generation;
        let task = cx.background_spawn(async move {
            let page = v.page(offset, &c);
            drop(v);
            page
        });
        cx.spawn(async move |weak, cx| {
            let page = task.await;
            let _ = weak.update(cx, |s, cx| {
                let p = &mut s.branches;
                if p.generation != generation {
                    return;
                }
                p.job = None;
                match page {
                    Ok(commits) => {
                        if let Some(v) = p.comparison.as_mut().and_then(Arc::get_mut) {
                            v.offset = offset;
                            v.commits = commits
                        }
                    }
                    Err(e) => p.error = Some(e.message()),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn choose_branch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.branches.entry() {
            let a = if e.current {
                Manage
            } else if e.local() {
                Switch
            } else if e.remote() {
                Create
            } else {
                Detach
            };
            self.branch_page(a, w, cx)
        }
    }
    fn branch_page(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.branches;
        if p.writing {
            return;
        }
        p.cancel();
        p.error = None;
        p.plan = None;
        p.comparison = None;
        if a != Create {
            p.issue = None;
        }
        p.page = a;
        p.deletion = None;
        if a == Merge {
            p.base = None;
        }
        let Some(e) = p.entry() else {
            p.error = Some("Select an existing commit first.");
            cx.notify();
            return;
        };
        let name = e.name().to_owned();
        let remote = e.remote();
        let r = e.reference.clone();
        match a {
            Quick | Manage => {
                w.focus(&p.query.focus_handle(cx), cx);
            }
            Copy | Favorite => {
                p.page = Manage;
                if a == Copy {
                    cx.write_to_clipboard(ClipboardItem::new_string(name))
                } else {
                    if !p.org.favorites.remove(&r) {
                        p.org.favorites.insert(r);
                    }
                    self.save_branches(None, w, cx)
                }
            }
            Create | Rename | Detach => {
                p.switch = false;
                p.track = remote;
                p.commit.update(cx, |v, cx| v.clear(w, cx));
                let start = if a == Rename {
                    name.as_str()
                } else if remote {
                    name.split_once('/').map_or("", |v| v.1)
                } else {
                    ""
                };
                p.name.update(cx, |v, cx| v.set_value(start, w, cx));
                w.focus(
                    &if a == Detach {
                        p.commit.focus_handle(cx)
                    } else {
                        p.name.focus_handle(cx)
                    },
                    cx,
                )
            }
            Compare | Merge | Delete => {
                p.message.update(cx, |v, cx| {
                    v.set_value(&format!("Merge branch '{name}'"), w, cx)
                });
                w.focus(&p.focus, cx);
                self.load_branches(Some(a), w, cx)
            }
            _ => w.focus(&p.focus, cx),
        }
        cx.notify()
    }
    fn confirm_branch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.branches;
        let Some(e) = p.entry() else { return };
        let custom = p.commit.read(cx).value();
        let source = if matches!(p.page, Create | Detach) && !custom.is_empty() {
            custom.to_owned()
        } else {
            e.reference.clone()
        };
        let name = p.name.read(cx).value().to_owned();
        let op = match p.page {
            Create => Change::Edit(Edit::Create {
                name,
                switch: p.switch,
                track: p.track && custom.is_empty(),
            }),
            Switch => Change::Edit(Edit::Switch),
            Rename => Change::Edit(Edit::Rename(name)),
            Delete => Change::Edit(Edit::Delete),
            Detach => Change::Edit(Edit::Detach),
            Merge => {
                let Some(plan) = p.plan.clone() else { return };
                Change::Merge(plan, p.message.read(cx).value().to_owned())
            }
            _ => return,
        };
        self.save_branches(Some((source, op)), w, cx)
    }
    fn save_branches(
        &mut self,
        change: Option<(String, Change)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &mut self.branches;
        let Some(b) = p.catalog.clone() else { return };
        if p.writing || self.repo.current.as_ref().is_none_or(|v| !b.matches(&v.1)) {
            return;
        }
        let mut org = p.org.clone();
        if let Some((source, Change::Edit(Edit::Create { name, .. }))) = &change {
            let reference = format!("refs/heads/{name}");
            org.issues.remove(&reference);
            if let Some((link, _, _)) = &p.issue {
                let mut link = link.clone();
                link.original = b
                    .get(source)
                    .map_or_else(|| source.clone(), |e| e.tip.clone());
                org.issues.insert(reference, link);
            }
        }
        let manual =
            matches!(&change,Some((_,Change::Merge(p,_))) if p.strategy()==Strategy::Conflicts);
        let write = change.is_some();
        p.writing = true;
        let location = b.snapshot().location.clone();
        if write {
            self.dismiss(w, cx);
            self.review.end_composition();
            self.lib.message = Some(format!(
                "{} · Checking branch operation…",
                display(&location.name.to_string_lossy())
            ))
        }
        let c = Cancel::default();
        if write {
            self.branches.stop = Some((location.git_dir.clone(), c.clone()))
        }
        let task = cx.background_spawn(async move {
            if let Some((source, op)) = change {
                if matches!(
                    &op,
                    Change::Edit(Edit::Switch | Edit::Detach | Edit::Create { switch: true, .. })
                        | Change::Merge(..)
                ) && let Some(head) = b.head()
                {
                    org.remember_head(
                        &b.snapshot().location.git_dir,
                        head.reference.clone(),
                        head.tip.clone(),
                    )
                }
                if matches!(&op, Change::Edit(Edit::Delete))
                    && let Some(e) = b.get(&source)
                {
                    org.last_deleted = Some((source.clone(), e.tip.clone()))
                }
                match op {
                    Change::Edit(edit) => {
                        match &edit {
                            Edit::Rename(n) => org.rename(&source, Some(format!("refs/heads/{n}"))),
                            Edit::Delete => org.rename(&source, None),
                            Edit::Switch => org.visit(source.clone()),
                            Edit::Create {
                                name, switch: true, ..
                            } => org.visit(format!("refs/heads/{name}")),
                            _ => (),
                        }
                        b.apply(&source, edit, &c)?;
                    }
                    Change::Merge(plan, msg) => {
                        if manual {
                            b.start_merge(&plan, &c)?
                        } else {
                            b.merge(&plan, &msg, &c)?;
                        }
                    }
                }
            }
            let saved = store(&b)
                .and_then(|s| s.save_organization(&b.snapshot().location.common_dir, &org))
                .is_ok();
            Ok::<_, Issue>(saved)
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.branches.writing = false;
                s.branches.stop = None;
                if write || !matches!(result, Ok(true)) {
                    let summary = match result {
                        Ok(true) if manual => "Merge paused for resolution.",
                        Ok(true) => "Branch operation complete.",
                        Ok(false) if write => "Git updated. Branch preferences could not be saved.",
                        Ok(false) => "Could not save branch preferences.",
                        Err(e) => e.message(),
                    };
                    s.lib.message = Some(format!(
                        "{} · {summary}",
                        display(&location.name.to_string_lossy())
                    ));
                }
                if write
                    && s.repo
                        .current
                        .as_ref()
                        .is_some_and(|v| v.1.location.common_dir == location.common_dir)
                {
                    s.branches.invalidate();
                    if manual
                        && result.is_ok()
                        && s.repo
                            .current
                            .as_ref()
                            .is_some_and(|v| v.1.location.git_dir == location.git_dir)
                    {
                        s.open_conflicts(cx)
                    }
                    s.refresh(Refresh::Full, cx)
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
}
enum Change {
    Edit(Edit),
    Merge(Arc<Plan>, String),
}
mod views;

#[cfg(test)]
mod tests {
    use super::{Compare, Shell, Switch, Theme};
    use crate::{Session, repository::support::Fixture, review};
    use gpui::TestAppContext;
    #[gpui::test]
    fn comparison_keeps_selected_sibling(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("a", "before");
        f.commit();
        f.git(&["worktree", "add", "-qb", "zeta", "../zeta"]);
        let id = String::from_utf8(f.git(&["rev-parse", "HEAD"]))
            .unwrap()
            .trim()
            .to_string();
        f.write("a", "after");
        f.commit();
        f.git(&["branch", "alpha"]);
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true)
        });
        let (view, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| view.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |s, cx| {
                s.compare_worktree("refs/heads/zeta".into(), id, w, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let p = &view.read(cx).branches;
            assert_eq!(p.entry().unwrap().reference, "refs/heads/zeta");
            assert_eq!(p.comparison.as_ref().unwrap().files.len(), 1)
        });
    }
    #[gpui::test]
    fn branch_picker_and_read_only_comparison(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("src/a.rs", "fn before() {}");
        f.commit();
        f.git(&["branch", "topic"]);
        f.write("src/a.rs", "fn after() {}");
        f.commit();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true)
        });
        let (view, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| view.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("f2");
        cx.run_until_parked();
        cx.update(|_, cx| assert!(view.read(cx).branches.entry().unwrap().current));
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).branches.page, Switch));
        cx.simulate_keystrokes("escape");
        cx.update(|w, cx| view.update(cx, |s, cx| s.branches(Compare, w, cx)));
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |s, cx| {
                let v = s.branches.comparison.clone().unwrap();
                assert_eq!(v.files.len(), 1);
                s.dismiss(w, cx);
                s.show_delta(v.delta.clone(), 0, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let s = view.read(cx);
            assert!(s.review.comparing());
            assert!(
                !s.review
                    .available(review::Action::Mutate(review::Write::Compose))
            );
        });
        assert_eq!(f.git(&["branch", "--show-current"]), b"main\n");
    }
}
