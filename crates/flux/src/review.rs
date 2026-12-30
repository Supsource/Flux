//! Tab-local navigation and a single cancellable comparison pipeline.
mod actions;
mod code;
mod composer;
mod layout;
mod view;
mod write;
use crate::{repository::display, shell::Shell};
use flux_core::registry::{Id, ReviewPreferences};
use flux_git::{
    Cancel, Change, FileStatus, Refresh, Status,
    diff::{self, Body, Comparison, ComparisonResult, Request, Row, syntax},
};
use flux_ui::*;
use gpui::{prelude::*, *};
use layout::*;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
pub use write::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Mutate(Write),
    Files,
    Viewer,
    Next,
    Prev,
    Forward,
    Back,
    Mode,
    Filter,
    Find,
    Space,
    Expand,
    Collapse,
    Edit,
    Relative,
    Absolute,
    Reveal,
    Copy,
    Hunk,
    Tree,
    Ignore,
    Wrap,
    Syntax,
    Inline,
    Font,
    Lines,
    Ignored,
    Ref,
    Options,
    Case,
    Match(bool),
    Gap(usize),
    Compare(Comparison),
    Group,
    Choose(usize),
    Zoom,
}
use self::Action::*;
#[derive(Default)]
struct Tab {
    git_dir: Option<PathBuf>,
    composing: bool,
    draft: Option<composer::Draft>,
    marked: HashSet<PathBuf>,
    browsing: bool,
    path: Option<PathBuf>,
    mode: Comparison,
    tree: bool,
    closed: HashSet<PathBuf>,
    group: usize,
    filter: Option<Entity<Input>>,
    find: Option<Entity<Input>>,
    search: bool,
    exact: bool,
    nav: UniformListScrollHandle,
    scroll: UniformListScrollHandle,
}
enum Node {
    Dir(PathBuf, usize),
    File(usize),
}
struct Document {
    result: ComparisonResult,
    images: [Option<Arc<RenderImage>>; 2],
    regular: bool,
}
impl Document {
    fn text(&self) -> Option<&diff::Text> {
        if let Body::Text(t) = &self.result.body {
            Some(t)
        } else {
            None
        }
    }
    fn new(mut result: ComparisonResult, root: &Path) -> Self {
        let regular = result.files[0].endpoint != diff::Endpoint::Commit
            && diff::working_file(root, &result.request.path).is_ok();
        let mut images = [None, None];
        if let Body::Images(bufs) = &mut result.body {
            for (slot, b) in images.iter_mut().zip(bufs) {
                if let Some(mut b) = b.take() {
                    for p in b.pixels_mut() {
                        p.0.swap(0, 2)
                    }
                    *slot = Some(Arc::new(RenderImage::new([image::Frame::new(b)])));
                }
            }
        }
        Self {
            result,
            images,
            regular,
        }
    }
}
#[derive(Default)]
struct Cache {
    doc: Option<Arc<Document>>,
    layout: Option<Arc<Layout>>,
    colors: Option<[Vec<syntax::Span>; 2]>,
    error: Option<&'static str>,
}
pub struct Review {
    comparison: Option<(Arc<flux_git::branches::FileComparison>, usize)>,
    writes: write::Writes,
    active: Option<Id>,
    tabs: HashMap<Id, Tab>,
    tab: Tab,
    nodes: Vec<Node>,
    files: Vec<usize>,
    pub ignored: bool,
    navigation: Option<Cancel>,
    pub(crate) width: f32,
    nav_width: f32,
    drag: Option<(Pixels, f32)>,
    options: bool,
    groups: bool,
    ratio: f32,
    resizing: Option<(Pixels, f32)>,
    rendered: Option<(bool, usize)>,
    zoom: usize,
    confirmation: FocusHandle,
    identity_job: Option<Cancel>,
    focus: FocusHandle,
    list: FocusHandle,
    epoch: u64,
    running: Option<Cancel>,
    pending: bool,
    cache: Cache,
    gaps: HashSet<usize>,
    full: bool,
    hunk: usize,
    hit: usize,
    x: f32,
    selection: Option<(usize, usize, usize)>,
    selecting: bool,
}
impl Review {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        Self {
            comparison: None,
            writes: Default::default(),
            active: None,
            tabs: Default::default(),
            tab: Default::default(),
            nodes: vec![],
            files: vec![],
            ignored: false,
            navigation: None,
            width: 800.,
            nav_width: CHANGE_WIDTH,
            drag: None,
            options: false,
            groups: false,
            ratio: 0.5,
            resizing: None,
            rendered: None,
            zoom: 0,
            confirmation: cx.focus_handle().tab_index(0),
            identity_job: None,
            focus: cx.focus_handle().tab_index(0),
            list: cx.focus_handle().tab_index(0),
            epoch: 0,
            running: None,
            pending: false,
            cache: Cache::default(),
            gaps: Default::default(),
            full: false,
            hunk: 0,
            hit: 0,
            x: 0.,
            selection: None,
            selecting: false,
        }
    }
    fn clear(&mut self, cx: &mut App) {
        self.writes.marks.clear();
        self.writes.anchor = None;
        self.epoch += 1;
        if let Some(c) = &self.running {
            c.cancel()
        }
        self.pending = false;
        let old = std::mem::take(&mut self.cache);
        if let Some(d) = &old.doc {
            for image in d.images.iter().flatten() {
                cx.drop_image(image.clone(), None)
            }
        }
        cx.background_spawn(async move { drop(old) }).detach();
        self.selection = None;
        self.selecting = false;
        self.hunk = 0;
        self.hit = 0;
        self.zoom = 0;
        self.x = 0.;
    }
    pub fn forget(&mut self, id: Id) {
        self.tabs.remove(&id);
    }
    pub fn end_composition(&mut self) {
        self.tab.composing = false;
        self.cancel_preview()
    }
    pub fn selected_path(&self) -> Option<&str> {
        self.tab.path.as_deref()?.to_str()
    }
    pub fn comparing(&self) -> bool {
        self.comparison.is_some()
    }
    pub fn suspend(&mut self, cx: &mut App) {
        self.comparison = None;
        self.leave();
        if let Some(c) = self.identity_job.take() {
            c.cancel()
        }
        self.clear(cx);
        if let Some(id) = self.active.take() {
            self.tabs.insert(id, std::mem::take(&mut self.tab));
        }
        if let Some(c) = self.navigation.take() {
            c.cancel()
        }
        self.nodes.clear();
        self.files.clear();
        self.groups = false;
        self.resizing = None;
        self.options = false;
        self.drag = None;
        self.gaps.clear();
        self.full = false
    }
    pub fn available(&self, a: Action) -> bool {
        if self.comparing()
            && matches!(
                a,
                Mutate(_)
                    | Filter
                    | Tree
                    | Ignored
                    | Group
                    | Choose(_)
                    | Edit
                    | Reveal
                    | Compare(_)
                    | Absolute
                    | Next
                    | Prev
            )
        {
            return false;
        }
        if self.active.is_none() {
            return false;
        }
        let d = self.cache.doc.as_ref();
        match a {
            Mutate(a) => self.can_write(a),
            Files | Filter | Tree | Ignored | Group => true,
            Next | Prev | Viewer | Absolute | Relative | Options | Compare(_) => {
                self.tab.path.is_some()
            }
            Reveal => d.is_some_and(|d| d.regular),
            Edit => d.is_some_and(|d| d.regular && d.text().is_some()),
            Ref => self.selection.is_some(),
            Hunk | Forward | Back => self
                .cache
                .layout
                .as_ref()
                .is_some_and(|l| !l.hunks.is_empty()),
            Zoom => d.is_some_and(|d| matches!(d.result.body, Body::Images(_))),
            _ => d.is_some_and(|d| d.text().is_some()),
        }
    }
    fn nav_size(&self) -> f32 {
        if !self.tab.browsing && self.tab.path.is_some() && self.width < REVIEW_MIN + 160. {
            0.
        } else {
            self.nav_width.min((self.width - REVIEW_MIN).max(160.))
        }
    }
    fn viewport(&self) -> f32 {
        self.width - self.nav_size()
    }
    fn spec(&self, p: ReviewPreferences) -> (bool, usize) {
        let split = p.split && self.viewport() >= SPLIT_MIN;
        let usable = if split {
            self.viewport() * self.ratio.min(1. - self.ratio) - GUTTER
        } else {
            self.viewport() - 2. * GUTTER
        };
        (
            split,
            if p.wrap {
                ((usable - 36.) / (p.font() * 0.63)).max(8.) as usize
            } else {
                usize::MAX
            },
        )
    }
}
const GROUPS: [&str; 6] = [
    "All",
    "Staged",
    "Unstaged",
    "Untracked",
    "Conflicts",
    "Ignored",
];
fn matches_group(f: &FileStatus, g: usize) -> bool {
    match g {
        1 => !matches!(f.index, Change::Clean | Change::Conflict),
        2 => !matches!(
            f.worktree,
            Change::Clean | Change::Conflict | Change::Untracked | Change::Ignored
        ),
        3 => f.worktree == Change::Untracked,
        4 => [f.index, f.worktree].contains(&Change::Conflict),
        5 => f.worktree == Change::Ignored,
        _ => true,
    }
}
fn input(label: &'static str, find: bool, cx: &mut Context<Shell>) -> Entity<Input> {
    let v = cx.new(|cx| Input::new(Field::Search, label, cx));
    cx.subscribe(&v, move |s, entity, _: &Edited, cx| {
        let tab = &s.review.tab;
        if find && tab.find.as_ref() == Some(&entity) {
            s.schedule(cx)
        } else if !find && tab.filter.as_ref() == Some(&entity) {
            s.rebuild(cx)
        }
    })
    .detach();
    v
}
impl Shell {
    pub fn review_size(&mut self, width: f32, cx: &mut Context<Self>) {
        let p = self.lib.data.review;
        let old = self.review.rendered;
        self.review.width = width;
        if width >= REVIEW_MIN + 160. {
            self.review.tab.browsing = false;
        }
        let new = self.review.spec(p);
        self.review.rendered = Some(new);
        if old.is_some_and(|old| old != new)
            && self.review.active.is_some()
            && self.review.tab.path.is_some()
        {
            let weak = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |s, cx| s.schedule(cx));
            })
        }
    }
    pub fn sync_review(&mut self, cx: &mut Context<Self>) {
        self.sync_history(cx);
        if self.history.active
            && let Some((v, _)) = &self.review.comparison
            && self
                .repo
                .current
                .as_ref()
                .is_some_and(|(_, snap)| v.matches_refs(snap))
        {
            return;
        }
        let unchanged = self
            .repo
            .current
            .as_ref()
            .is_some_and(|(_, s)| self.branches.unchanged(s));
        if unchanged && self.review.comparing() {
            return;
        }
        if !unchanged {
            self.branches.invalidate();
        }
        if self.review.comparison.take().is_some() {
            self.lib.message =
                Some("Comparison closed on refresh. Reopen to compare updated refs.".into())
        }
        let r = &mut self.review;
        r.clear(cx);
        r.tabs.retain(|id, _| self.lib.data.tabs.contains(id));
        if self
            .repo
            .current
            .as_ref()
            .is_none_or(|(_, snap)| snap.status.is_none())
        {
            r.suspend(cx);
            return;
        }
        if let Some(id) = self.lib.data.active
            && r.active != Some(id)
        {
            r.active = Some(id);
            r.tab = r.tabs.remove(&id).unwrap_or_else(|| Tab {
                filter: Some(input("Filter files", false, cx)),
                find: Some(input("Find in unfolded lines", true, cx)),
                ..Default::default()
            });
        }
        if let Some((_, snap)) = &self.repo.current {
            let dir = &snap.location.git_dir;
            if r.tab.git_dir.as_ref().is_some_and(|v| v != dir) {
                r.leave();
                r.tab.draft = None;
                r.tab.composing = false;
                r.tab.marked.clear();
            }
            r.tab.git_dir = Some(dir.clone());
        }
        if let Some(d) = &mut r.tab.draft {
            d.info = None;
            if d.undo.as_ref().is_some_and(|u| {
                self.repo
                    .current
                    .as_ref()
                    .is_none_or(|(_, s)| !u.matches(s))
            }) {
                d.undo = None;
            }
        }
        if self.review.tab.composing {
            self.load_identity(cx)
        }
        self.rebuild(cx)
    }
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        let snap = snap.clone();
        let r = &mut self.review;
        if let Some(c) = r.navigation.take() {
            c.cancel()
        }
        let cancel = Cancel::default();
        r.navigation = Some(cancel.clone());
        let tab = &r.tab;
        let q = tab
            .filter
            .as_ref()
            .map(|i| i.read(cx).value().to_lowercase())
            .unwrap_or_default();
        let (tree, group, closed) = (tab.tree, tab.group, tab.closed.clone());
        let old = (std::mem::take(&mut r.nodes), std::mem::take(&mut r.files));
        let task = cx.background_spawn(async move {
            drop(old);
            let files = snap
                .status
                .as_ref()
                .and_then(|s| s.files.as_deref())
                .unwrap_or_default();
            let mut nodes = vec![];
            let mut indices = vec![];

            let mut dirs = HashMap::new();
            for (i, file) in files.iter().enumerate() {
                if cancel.check().is_err() {
                    return None;
                }
                if !matches_group(file, group)
                    || (!q.is_empty() && !file.path.to_string_lossy().to_lowercase().contains(&q))
                {
                    continue;
                }
                indices.push(i);
                if tree {
                    let mut hidden = false;
                    for d in file
                        .path
                        .ancestors()
                        .skip(1)
                        .filter(|p| !p.as_os_str().is_empty())
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                    {
                        let pos = *dirs.entry(d).or_insert_with(|| {
                            nodes.push(Node::Dir(d.to_owned(), 0));
                            nodes.len() - 1
                        });
                        if let Node::Dir(_, count) = &mut nodes[pos] {
                            *count += 1
                        }
                        if closed.contains(d) {
                            hidden = true;
                            break;
                        }
                    }
                    if hidden {
                        continue;
                    }
                }
                nodes.push(Node::File(i));
            }

            cancel.check().ok()?;
            Some((cancel, nodes, indices))
        });
        cx.spawn(async move |weak, cx| {
            if let Some((cancel, nodes, indices)) = task.await {
                let _ = weak.update(cx, |s, cx| {
                    if cancel.check().is_err() {
                        return;
                    }
                    let r = &mut s.review;
                    r.navigation = None;
                    r.nodes = nodes;
                    r.files = indices;
                    let Some((_, snap)) = &s.repo.current else {
                        return;
                    };
                    let files = snap
                        .status
                        .as_ref()
                        .and_then(|s| s.files.as_deref())
                        .unwrap_or_default();
                    let tab = &r.tab;
                    let choice = r
                        .files
                        .iter()
                        .find(|&&i| Some(&files[i].path) == tab.path.as_ref())
                        .or(r.files.first())
                        .copied();
                    if let Some(j) = choice
                        && let Some(i) = r
                            .nodes
                            .iter()
                            .position(|v| matches!(v,Node::File(k) if *k==j))
                    {
                        tab.nav.scroll_to_item(i, ScrollStrategy::Nearest)
                    }
                    s.select_file(choice, cx);
                });
            }
        })
        .detach();
        cx.notify();
    }
    fn select_file(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let r = &mut self.review;
        let path = index
            .and_then(|i| {
                self.repo
                    .current
                    .as_ref()?
                    .1
                    .status
                    .as_ref()?
                    .files
                    .as_ref()?
                    .get(i)
            })
            .map(|f| f.path.clone());
        if path == r.tab.path
            && let Some(doc) = &r.cache.doc
            && doc.result.request.comparison == r.tab.mode
        {
            cx.notify();
            return;
        }
        if path != r.tab.path {
            r.cancel_preview();
            r.tab.path = path;
            r.tab.scroll = Default::default();
            r.gaps.clear();
            r.full = false;
            r.clear(cx);
        }
        self.schedule(cx)
    }
    fn schedule(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some((repo, snap)) = self.repo.current.clone() else {
            return;
        };
        let p = self.lib.data.review;
        let r = &mut self.review;
        let Some(path) = r.tab.path.clone() else {
            return;
        };
        let req = Request::new(&snap, path, r.tab.mode, p.ignore);
        if r.cache
            .doc
            .as_ref()
            .is_some_and(|d| d.result.request != req)
        {
            r.clear(cx)
        }
        r.rendered = Some(r.spec(p));
        r.epoch += 1;
        if let Some(c) = &r.running {
            c.cancel();
            r.pending = true;
            return;
        }
        let epoch = r.epoch;
        let cancel = Cancel::default();
        r.running = Some(cancel.clone());
        let comparison = r.comparison.clone();
        let cached = r.cache.doc.clone();
        let colors = r.cache.colors.is_none() && !p.plain;
        let (split, cols) = r.spec(p);
        let q = if r.tab.search {
            r.tab
                .find
                .as_ref()
                .map(|v| v.read(cx).value().to_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let options = Projection {
            split,
            cols,
            context: if r.full { usize::MAX } else { p.context() },
            gaps: r.gaps.clone(),
            query: q,
            exact: r.tab.exact,
        };
        let worker = cancel.clone();
        let task = cx.background_spawn(async move {
            let doc = match cached {
                Some(d) => d,
                None => Arc::new(Document::new(
                    if let Some((v, i)) = comparison {
                        v.file(i, req.ignore_space, &worker)?
                    } else {
                        repo.compare(&snap, req, &worker)?
                    },
                    &snap.location.root,
                )),
            };
            let layout = doc
                .text()
                .map(|t| options.build(t, &worker))
                .transpose()?
                .map(Arc::new);
            worker.check()?;
            Ok::<_, flux_git::Error>((doc, layout))
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let paint = weak
                .update(cx, |s, cx| {
                    let r = &mut s.review;
                    if r.epoch != epoch {
                        return None;
                    }
                    cx.notify();
                    match result {
                        Err(e) => {
                            r.cache.error = Some(e.message());
                            None
                        }
                        Ok((doc, layout)) => {
                            r.cache.error = None;
                            r.cache.doc = Some(doc.clone());
                            r.cache.layout = layout;
                            r.hit = 0;
                            if let Some(l) = &r.cache.layout {
                                r.hunk = r.hunk.min(l.hunks.len().saturating_sub(1));
                                if let Some(h) = l.hits.first() {
                                    r.tab.scroll.scroll_to_item(h.row, ScrollStrategy::Center)
                                }
                            }
                            (colors && doc.text().is_some()).then_some(doc)
                        }
                    }
                })
                .ok()
                .flatten();
            if let Some(d) = paint {
                let spans = cx
                    .background_spawn(async move {
                        let t = d.text()?;
                        let parse = |i: usize| {
                            syntax::highlight(&d.result.files[i].path, &t.sources[i].text, &cancel)
                                .ok()
                        };
                        Some([parse(0)?, parse(1)?])
                    })
                    .await;
                let _ = weak.update(cx, |s, cx| {
                    if s.review.epoch == epoch {
                        s.review.cache.colors = spans;
                        cx.notify()
                    }
                });
            }
            let _ = weak.update(cx, |s, cx| {
                s.review.running = None;
                if std::mem::take(&mut s.review.pending) {
                    s.schedule(cx)
                } else {
                    cx.notify()
                }
            });
        })
        .detach()
    }
}
#[cfg(test)]
mod tests;
impl Shell {
    pub(crate) fn exit_delta(&mut self, cx: &mut Context<Self>) {
        self.review.comparison = None;
        self.sync_review(cx);
        cx.notify()
    }
}

pub(crate) fn line_style(t: Theme, added: Option<bool>) -> (Hsla, Hsla, &'static str) {
    match added {
        None => (t.background, t.muted, " "),
        Some(false) => (t.git.removed_line, t.git.deleted, "−"),
        Some(true) => (t.git.added_line, t.git.added, "+"),
    }
}
