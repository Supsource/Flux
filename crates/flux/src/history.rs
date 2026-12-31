//! History jobs publish only to the session and selection that requested them.
use crate::{repository::display, shell::Shell};
use flux_git::{
    Cancel, Refresh,
    branches::{Catalog, FileComparison, Issue},
    history::{Scope, *},
};
use flux_ui::*;
use gpui::{prelude::*, *};
use std::{path::PathBuf, sync::Arc};
mod operations;
mod resolve;
pub use resolve::Resolve;
mod view;
use operations::Desk;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    SaveStash,
    ApplyStash,
    PopStash,
    DropStash,
    InspectStash,
    Recover,
    ReloadLog,
    VerifyRecord,
    Conflicts,
    Stashes,
    Ledger,
    Reflog,
    Investigate,
    Bisect,
    Rewrite,
    Pick,
    Revert,
    Soft,
    Mixed,
    Queue,
    Search,
    Jump,
    Head,
    Graph,
    Details,
    Files,
    Copy,
    Pin,
    Compare,
    Path,
    Tag,
    Branch,
    Parent,
    Next,
    Previous,
    Reload,
    Changes,
    Open,
}

#[derive(Default)]
enum Inspector {
    #[default]
    Summary,
    Tree(PathBuf, Vec<Item>),
    Create,
    Delete(Tag),
    Actions,
}
struct Selection {
    id: String,
    detail: Detail,
    files: Result<Arc<FileComparison>, Issue>,
    parent: usize,
}
pub struct Panel {
    pub active: bool,
    editor: Option<resolve::Editor>,
    drafts: Vec<resolve::Buffer>,
    discard_warning: bool,
    desk: Option<Desk>,
    bisect_focus: Option<String>,
    queue: Vec<String>,
    query: Query,
    search: Entity<Input>,
    name: Entity<Input>,
    message: Entity<Input>,
    pub(crate) focus: FocusHandle,
    details: FocusHandle,
    files: FocusHandle,
    scroll: UniformListScrollHandle,
    rows: Vec<Arc<Row>>,
    walk: Option<Walk>,
    commits: Arc<CommitCache>,
    cache: std::collections::VecDeque<Selection>,
    saved: std::collections::HashMap<PathBuf, (Query, String)>,
    restore: Option<String>,
    page: Cancel,
    job: Cancel,
    generation: u64,
    busy: bool,
    selected: usize,
    hits: Vec<usize>,
    selection: Option<Selection>,
    inspector: Inspector,
    pin: Option<String>,
    error: Option<&'static str>,
    back: Vec<Query>,
    drag: Option<(Pixels, f32)>,
    offset: usize,
}
impl Panel {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        Self {
            active: false,
            editor: None,
            drafts: vec![],
            discard_warning: false,
            desk: None,
            bisect_focus: None,
            queue: vec![],
            query: Query::default(),
            search: cx.new(|cx| {
                Input::new(
                    Field::Search,
                    "Message, author:, path:, ref:, id:, loaded:",
                    cx,
                )
            }),
            name: cx.new(|cx| Input::new(Field::Single, "Local tag name", cx)),
            message: cx.new(|cx| Input::new(Field::Multi, "Annotation (optional)", cx)),
            focus: cx.focus_handle(),
            details: cx.focus_handle(),
            files: cx.focus_handle(),
            scroll: Default::default(),
            rows: vec![],
            walk: None,
            commits: Default::default(),
            cache: Default::default(),
            saved: Default::default(),
            restore: None,
            page: Cancel::default(),
            job: Cancel::default(),
            generation: 0,
            busy: false,
            selected: 0,
            hits: vec![],
            selection: None,
            inspector: Inspector::Summary,
            pin: None,
            error: None,
            back: vec![],
            drag: None,
            offset: 0,
        }
    }
    fn interrupt(&mut self) {
        self.generation += 1;
        self.job.cancel();
        self.job = Cancel::default();
        self.busy = false;
    }
    fn reset(&mut self, cx: &App) {
        self.editor = None;
        self.interrupt();
        self.page.cancel();
        self.page = Cancel::default();
        if let Some(w) = self.walk.take() {
            cx.background_executor()
                .spawn(async move { drop(w) })
                .detach()
        }
        self.cache.clear();
        self.hits.clear();
        self.rows.clear();
        self.selection = None;
        self.selected = 0;
        self.offset = 0;
        self.inspector = Inspector::Summary;
        self.error = None;
        self.scroll = Default::default();
    }
    pub fn park(&mut self, cx: &mut Context<Shell>) {
        if let (Some(w), Some(row)) = (&self.walk, self.rows.get(self.selected)) {
            if self.saved.len() >= 16 {
                self.saved.clear()
            }
            self.saved.insert(
                w.catalog.snapshot().location.git_dir.clone(),
                (self.query.clone(), row.id.clone()),
            );
        }
        self.leave(cx)
    }
    pub fn leave(&mut self, cx: &mut Context<Shell>) {
        self.reset(cx);
        self.restore = None;
        self.active = false;
        self.desk = None;
        self.bisect_focus = None;
        self.queue.clear();
        self.query = Query::default();
        self.pin = None;
        self.back.clear();
        self.search = cx.new(|cx| {
            Input::new(
                Field::Search,
                "Message, author:, path:, ref:, id:, loaded:",
                cx,
            )
        });
        self.name = cx.new(|cx| Input::new(Field::Single, "Local tag name", cx));
        self.message = cx.new(|cx| Input::new(Field::Multi, "Annotation (optional)", cx));
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.page.cancel();
        self.job.cancel()
    }
}
impl Shell {
    pub fn timeline_available(&self, a: Action) -> bool {
        use self::Action::*;
        let h = &self.history;
        if self.repo.current.is_none() || self.lib.opening {
            return false;
        }
        match a {
            Conflicts | Stashes | Ledger | Reflog => {
                !self.review.comparing() && !self.branches.writing
            }
            Open => !h.active || h.desk.is_some() || h.editor.is_some(),
            _ if h.editor.is_some() => false,
            SaveStash | ApplyStash | PopStash | DropStash | InspectStash | Recover | ReloadLog
            | VerifyRecord => self.desk_available(a),
            _ if h.desk.is_some() => false,
            Changes => h.active,
            Path => (!h.active || self.review.comparing()) && self.review.selected_path().is_some(),
            _ if !h.active || self.review.comparing() => false,
            Graph | Reload | Search | Jump | Head => true,
            Next => h.selected + 1 < h.rows.len(),
            Previous => h.selected > 0,
            Parent => h
                .selection
                .as_ref()
                .is_some_and(|s| !s.detail.parents.is_empty()),
            Files => h
                .selection
                .as_ref()
                .is_some_and(|s| s.files.as_ref().is_ok_and(|v| !v.files.is_empty())),
            Compare => {
                h.selection.is_some() && h.walk.as_ref().is_some_and(|w| w.catalog.head().is_some())
            }
            Tag | Branch => {
                h.selection.is_some()
                    && !self.branches.writing
                    && !self.sync.busy()
                    && !self.review.writing()
            }
            _ => h.selection.is_some(),
        }
    }
    pub fn timeline(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        use self::Action::*;
        if !self.timeline_available(a) {
            return;
        }
        let h = &mut self.history;
        match a {
            Stashes | Reflog | Ledger | Rewrite | Pick | Revert | Soft | Mixed | Queue => {
                self.advanced_action(a, w, cx)
            }
            SaveStash | ApplyStash | PopStash | DropStash | InspectStash | Recover | ReloadLog
            | VerifyRecord => self.desk_action(a, w, cx),
            Investigate | Bisect => self.investigate(a == Bisect, None, w, cx),
            Conflicts => {
                w.focus(&self.history.focus, cx);
                self.open_conflicts(cx)
            }
            Open | Changes => self.toggle_history(w, cx),
            Path => {
                if let Some(path) = self.review.selected_path().map(str::to_owned) {
                    if self.review.comparing() {
                        self.exit_delta(cx)
                    }
                    self.file_history(path, w, cx)
                }
            }
            Search | Jump => {
                if a == Jump {
                    h.search.update(cx, |i, cx| i.set_value("id:", w, cx))
                }
                w.focus(&h.search.focus_handle(cx), cx)
            }
            Graph => w.focus(&h.focus, cx),
            Files | Details => {
                h.inspector = Inspector::Summary;
                w.focus(if a == Files { &h.files } else { &h.details }, cx)
            }
            Head | Next | Previous | Parent => {
                w.focus(&h.focus, cx);
                self.history_key(
                    match a {
                        Head => "h",
                        Next => "down",
                        Previous => "up",
                        _ => "p",
                    },
                    w,
                    cx,
                );
            }
            Reload => {
                self.history_page(true, cx);
                self.refresh(Refresh::Full, cx)
            }
            Tag => {
                h.inspector = Inspector::Create;
                h.name.update(cx, |v, cx| v.clear(w, cx));
                h.message.update(cx, |v, cx| v.clear(w, cx));
                w.focus(&h.name.focus_handle(cx), cx)
            }
            Compare => {
                h.pin = None;
                self.compare_history(false, cx)
            }
            Copy | Pin | Branch => {
                if let Some(sel) = &h.selection {
                    let id = sel.id.clone();
                    match a {
                        Copy => cx.write_to_clipboard(ClipboardItem::new_string(id)),
                        Pin => {
                            h.pin = Some(id);
                            h.inspector = Inspector::Actions
                        }
                        _ => self.branch_at(crate::branches::Action::Create, id, w, cx),
                    }
                }
            }
        }
        cx.notify()
    }
    pub(crate) fn run_history(&mut self, sha: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.repo.current.is_none()
            || self.lib.opening
            || self.review.comparing()
            || self.history.editor.is_some()
            || self.history.desk.is_some()
        {
            return;
        }
        self.history.active = true;
        w.focus(&self.history.focus, cx);
        self.navigate(
            Query {
                scope: Scope::Tip(sha),
                ..Default::default()
            },
            cx,
        )
    }
    pub fn file_history(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        self.history.active = true;
        w.focus(&self.history.focus, cx);
        self.navigate(
            Query {
                path,
                ..Default::default()
            },
            cx,
        )
    }
    pub fn toggle_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.repo.current.is_none() || self.lib.opening {
            return;
        }
        if self.review.comparing() {
            self.exit_delta(cx)
        }
        if self.history.active && self.history.desk.take().is_none() {
            self.history.leave(cx)
        } else {
            self.history.active = true;
            w.focus(&self.history.focus, cx);
            self.history_page(true, cx)
        }
        cx.notify()
    }
    pub fn sync_history(&mut self, cx: &mut Context<Self>) {
        if self.history.desk.is_some() || self.history.editor.is_some() {
            return;
        }
        if !self.history.active
            && let Some((_, s)) = &self.repo.current
            && let Some((q, id)) = self.history.saved.remove(&s.location.git_dir)
        {
            self.history.active = true;
            self.history.query = q;
            self.history.restore = Some(id);
            self.history_page(true, cx);
            return;
        }
        if self.history.active
            && let Some((_, s)) = &self.repo.current
            && self
                .history
                .walk
                .as_ref()
                .is_some_and(|w| w.catalog.snapshot().metadata != s.metadata)
        {
            self.history.restore = self
                .history
                .rows
                .get(self.history.selected)
                .map(|r| r.id.clone());
            self.history_page(true, cx)
        }
    }
    fn history_job<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(Cancel) -> Result<T, Issue> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let h = &mut self.history;
        h.interrupt();
        h.busy = true;
        h.error = None;
        let generation = h.generation;
        let c = h.job.clone();
        let task = cx.background_spawn(async move { work(c) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            if weak.read_with(cx, |s, _| s.history.generation).ok() != Some(generation) {
                cx.background_spawn(async move { drop(result) }).detach();
                return;
            }
            let _ = weak.update(cx, |s, cx| {
                s.history.busy = false;
                match result {
                    Ok(v) => done(s, v, cx),
                    Err(e) => s.history.error = Some(e.message()),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn history_page(&mut self, new: bool, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let h = &mut self.history;
        let cached = h
            .walk
            .as_ref()
            .filter(|w| w.catalog.matches(&snap))
            .map(|w| w.catalog.clone());
        if new {
            h.reset(cx)
        } else if h.busy || h.walk.is_none() {
            return;
        }
        let old = h.walk.take();
        let q = h.query.clone();
        let token = h.page.clone();
        self.history_job(
            cx,
            move |_| {
                let mut w = match old {
                    Some(w) => w,
                    None => match cached {
                        Some(b) => b,
                        None => Arc::new(Catalog::inspect(snap, &token)?),
                    }
                    .walk(&q, &token)?,
                };
                let rows = w
                    .cursor
                    .page(128)?
                    .into_iter()
                    .map(Arc::new)
                    .collect::<Vec<_>>();
                Ok((w, rows))
            },
            |s, (w, rows), cx| {
                let h = &mut s.history;
                if s.repo
                    .current
                    .as_ref()
                    .is_none_or(|v| v.1.metadata != w.catalog.snapshot().metadata)
                {
                    s.history_page(true, cx);
                    return;
                }
                h.walk = Some(w);
                if rows.is_empty() {
                    return;
                }
                if h.rows.len() >= 2048 {
                    h.offset += 128;
                    h.rows.drain(..128);
                }
                h.hits.clear();
                let next = h.rows.len();
                h.rows.extend(rows);
                let target = h
                    .restore
                    .take()
                    .and_then(|id| h.rows.iter().position(|r| r.id == id))
                    .unwrap_or(next);
                s.select_history(target, 0, cx)
            },
        )
    }
    fn select_history(&mut self, i: usize, parent: usize, cx: &mut Context<Self>) {
        let h = &mut self.history;
        let (Some(w), Some(r)) = (&h.walk, h.rows.get(i)) else {
            return;
        };
        let a = w.catalog.clone();
        let id = r.id.clone();
        h.selected = i;
        if let Some(prev) = h.selection.take()
            && prev.files.as_ref().is_ok_and(|v| v.files.len() < 512)
            && prev.detail.message.len() < 65536
        {
            if h.cache.len() >= 8 {
                h.cache.pop_front();
            }
            h.cache.push_back(prev);
        }
        h.inspector = Inspector::Summary;
        h.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        if let Some(j) = h
            .cache
            .iter()
            .position(|v| v.id == id && v.parent == parent)
        {
            h.interrupt();
            h.selection = h.cache.remove(j);
            h.error = None;
            cx.notify();
            return;
        }
        let cache = h.commits.clone();
        self.history_job(
            cx,
            move |c| {
                let detail = a.cached_detail(&id, &c, &cache)?;
                let files = a.changes(&id, parent, &c).map(Arc::new);
                Ok(Selection {
                    id,
                    detail,
                    files,
                    parent,
                })
            },
            |s, v, _| s.history.selection = Some(v),
        )
    }
    fn navigate(&mut self, q: Query, cx: &mut Context<Self>) {
        let h = &mut self.history;
        if h.back.len() == 32 {
            h.back.remove(0);
        }
        h.back.push(std::mem::replace(&mut h.query, q));
        self.history_page(true, cx)
    }
    fn history_hit(&mut self, back: bool, cx: &mut Context<Self>) {
        let h = &self.history;
        let next = if back {
            h.hits
                .iter()
                .rev()
                .find(|&&i| i < h.selected)
                .or_else(|| h.hits.last())
        } else {
            h.hits
                .iter()
                .find(|&&i| i > h.selected)
                .or_else(|| h.hits.first())
        };
        if let Some(&i) = next {
            self.select_history(i, 0, cx)
        }
    }
    fn find_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let h = &mut self.history;
        let text = h.search.read(cx).value().trim().to_owned();
        w.focus(&h.focus, cx);
        if let Some(term) = text.strip_prefix("loaded:") {
            if h.walk.is_none() {
                return;
            }
            let term = term.to_lowercase();
            let rows = h.rows.clone();
            self.history_job(
                cx,
                move |c| {
                    let mut hits = vec![];
                    for (i, r) in rows.iter().enumerate() {
                        if i % 32 == 0 {
                            c.check()?;
                        }
                        if [&r.id, &r.author, &r.email, &r.subject]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&term))
                        {
                            hits.push(i)
                        }
                    }
                    Ok(hits)
                },
                |s, hits, cx| {
                    s.history.hits = hits;
                    if s.history.hits.is_empty() {
                        s.history.error = Some("No match in loaded rows")
                    } else {
                        s.history_hit(false, cx)
                    }
                },
            );
            return;
        }
        let mut q = Query {
            scope: h.query.scope.clone(),
            first_parent: h.query.first_parent,
            ..Default::default()
        };
        match text.split_once(':') {
            Some(("count" | "changed", v)) => {
                q.path = h.query.path.clone();
                q.author = h.query.author.clone();
                q.since = h.query.since.clone();
                q.until = h.query.until.clone();
                q.case_sensitive = true;
                q.content = Some(if text.starts_with("count:") {
                    Content::Occurrences(v.into())
                } else {
                    Content::ChangedLines(v.into())
                });
            }
            Some(("lines", v)) => {
                let Some((range, path)) = v.split_once(':') else {
                    h.error = Some("Use lines:1-10:path");
                    cx.notify();
                    return;
                };
                let Some((a, b)) = range
                    .split_once('-')
                    .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                else {
                    h.error = Some("Use lines:1-10:path");
                    cx.notify();
                    return;
                };
                q.path = path.into();
                q.content = Some(Content::Lines(a, b));
            }
            Some(("ref" | "id", v)) => q.scope = Scope::Tip(v.into()),
            Some(("author", v)) => q.author = v.into(),
            Some(("path", v)) => q.path = v.into(),
            Some(("tags", v)) => q.scope = Scope::Tags(v.into()),
            Some(("date", v)) if v.contains("..") => {
                if let Some((start, end)) = v.split_once("..") {
                    q.since = start.into();
                    q.until = end.into()
                }
            }
            Some(("tag", v)) => q.scope = Scope::Tip(format!("refs/tags/{v}")),
            Some(("branch", v)) => q.scope = Scope::Tip(format!("refs/heads/{v}")),
            Some(("since", v)) => q.since = v.into(),
            Some(("until", v)) => q.until = v.into(),
            Some(("case", v)) => {
                q.message = v.into();
                q.case_sensitive = true
            }
            _ if text == "merges" => q.merges = Some(true),
            _ if text == "linear" => q.merges = Some(false),
            _ => q.message = text,
        }
        self.navigate(q, cx)
    }
    fn tree(&mut self, dir: PathBuf, key: String, cx: &mut Context<Self>) {
        let Some(w) = &self.history.walk else { return };
        let a = w.catalog.clone();
        self.history_job(
            cx,
            move |c| a.directory(&key, &c),
            move |s, items, _| s.history.inspector = Inspector::Tree(dir, items),
        )
    }
    fn compare_history(&mut self, relative: bool, cx: &mut Context<Self>) {
        let h = &self.history;
        let (Some(w), Some(sel)) = (&h.walk, &h.selection) else {
            return;
        };
        let a = w.catalog.clone();
        let id = sel.id.clone();
        let Some(base) = h.pin.clone().or_else(|| a.head().map(|e| e.tip.clone())) else {
            return;
        };
        self.history_job(
            cx,
            move |c| a.compare(&base, &id, relative, &c),
            |s, v, cx| {
                if v.files.is_empty() {
                    s.history.error = Some("No file differences")
                } else {
                    s.show_delta(v.delta, 0, cx)
                }
            },
        )
    }
    fn edit_tag(&mut self, cx: &mut Context<Self>) {
        let h = &self.history;
        if self.branches.writing || self.review.writing() || self.sync.busy() {
            return;
        }
        let (Some(w), Some(sel)) = (&h.walk, &h.selection) else {
            return;
        };
        let a = w.catalog.clone();
        let (name, op) = match &h.inspector {
            Inspector::Create => (
                h.name.read(cx).value().into(),
                TagEdit::Create {
                    commit: sel.id.clone(),
                    message: h.message.read(cx).value().into(),
                },
            ),
            Inspector::Delete(t) => (
                t.name.clone(),
                TagEdit::Delete {
                    expected: t.raw.clone(),
                },
            ),
            _ => return,
        };
        let dir = a.snapshot().location.git_dir.clone();
        let c = Cancel::default();
        self.branches.writing = true;
        self.branches.stop = Some((dir.clone(), c.clone()));
        self.history.inspector = Inspector::Summary;
        let task = cx.background_spawn(async move { a.tag(&name, op, &c) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                s.branches.writing = false;
                s.branches.stop = None;
                s.lib.message = Some(
                    match result {
                        Ok(()) => "Local tag updated",
                        Err(Issue::Name) => "Invalid local tag name",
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
    pub fn history_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let h = &mut self.history;
        if h.editor.is_some() {
            return self.resolve_key(key, w, cx);
        }
        if h.desk.is_some() {
            return self.desk_key(key, w, cx);
        }
        if key == "escape" {
            h.inspector = Inspector::Summary;
            w.focus(&h.focus, cx);
            cx.notify();
            return true;
        }
        if h.search.focus_handle(cx).is_focused(w) && key == "enter" {
            self.find_history(w, cx);
            return true;
        }
        if !h.focus.is_focused(w) {
            return false;
        }
        match key {
            "up" | "down" | "home" | "end" => {
                let last = h.rows.len().saturating_sub(1);
                let i = match key {
                    "up" => h.selected.saturating_sub(1),
                    "home" => 0,
                    "end" => last,
                    _ => (h.selected + 1).min(last),
                };
                self.select_history(i, 0, cx)
            }
            "/" => w.focus(&h.search.focus_handle(cx), cx),
            "enter" => {
                if let Some(sel) = &h.selection
                    && let Ok(v) = &sel.files
                {
                    let v = v.clone();
                    self.show_delta(v, 0, cx)
                }
            }
            "n" | "b" if !h.hits.is_empty() => self.history_hit(key == "b", cx),
            "h" => self.navigate(Query::default(), cx),
            "p" if h.selection.is_some() => {
                if let Some(key) = h
                    .selection
                    .as_ref()
                    .and_then(|sel| sel.detail.parents.first())
                    .cloned()
                {
                    self.navigate(
                        Query {
                            scope: Scope::Tip(key),
                            ..Default::default()
                        },
                        cx,
                    )
                }
            }
            "i" => self.timeline(Action::Investigate, w, cx),
            "g" => self.timeline(Action::Bisect, w, cx),
            "r" => self.timeline(Action::Rewrite, w, cx),
            "space" => {
                h.inspector = Inspector::Actions;
                cx.notify()
            }
            "pagedown" if h.walk.as_ref().is_some_and(|w| w.cursor.more()) => {
                self.history_page(false, cx)
            }
            _ => return false,
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::Shell;
    use crate::{Session, repository::support::Fixture};
    use flux_git::Refresh;
    use flux_ui::Theme;
    use gpui::TestAppContext;
    #[gpui::test]
    fn history_selection_refresh_and_return(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("a", "a");
        f.commit();
        f.write("a", "b");
        f.commit();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(v.read(cx).history.rows.len(), 2));
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(v.read(cx).history.selected, 1));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.update(|_, cx| {
            v.update(cx, |s, cx| {
                assert!(s.review.comparing());
                s.refresh(Refresh::Full, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert!(v.read(cx).review.comparing()));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|_, cx| {
            v.update(cx, |s, cx| {
                assert!(!s.review.comparing() && s.history.active);
                s.select_history(0, 0, cx);
                s.select_history(1, 0, cx)
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let h = &v.read(cx).history;
            assert_eq!(h.selection.as_ref().unwrap().id, h.rows[1].id)
        });
        for (query, count) in [("loaded:Fixture", 2), ("path:a", 2), ("author:no-match", 0)] {
            cx.update(|w, cx| {
                v.update(cx, |s, cx| {
                    s.history
                        .search
                        .update(cx, |i, cx| i.set_value(query, w, cx));
                    s.find_history(w, cx)
                })
            });
            cx.run_until_parked();
            cx.update(|_, cx| {
                let h = &v.read(cx).history;
                assert_eq!(
                    if query.starts_with("loaded:") {
                        h.hits.len()
                    } else {
                        h.rows.len()
                    },
                    count
                )
            });
        }
        cx.simulate_keystrokes("f3");
        cx.run_until_parked();
        cx.update(|_, cx| assert!(!v.read(cx).history.active));
    }
}
