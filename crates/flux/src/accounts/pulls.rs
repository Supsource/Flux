//! Hosted review has no access to staging or working-tree mutation commands.
use super::*;
use flux_auth::pulls::Anchor;
use flux_auth::pulls::*;
use std::{collections::HashSet, sync::Arc};

pub(super) struct Board {
    project: Project,
    response: Option<Response>,
    filter: Filter,
    page: u16,
    search: Entity<Input>,
    message: Entity<Input>,
    base: Entity<Input>,
    head: Entity<Input>,
    title: Entity<Input>,
    description: Entity<Input>,
    creating: bool,
    confirm: Option<Query>,
    file: Option<usize>,
    lines: Arc<Patch>,
    split: bool,
    start: Option<usize>,
    anchor: Option<Anchor>,
    reply: Option<u64>,
    viewed: HashSet<String>,
}
pub(super) fn field(cx: &mut Context<Shell>, kind: Field, label: &'static str) -> Entity<Input> {
    let input = cx.new(|cx| Input::new(kind, label, cx));
    cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify())
        .detach();
    input
}
impl Board {
    fn new(project: Project, cx: &mut Context<Shell>) -> Self {
        Self {
            project,
            response: None,
            filter: Filter::Open,
            page: 1,
            search: field(cx, Field::Search, "Filter page by title, number or author"),
            message: field(cx, Field::Multi, "Write a comment or review summary"),
            base: field(cx, Field::Single, "Base branch"),
            head: field(cx, Field::Single, "Published head branch"),
            title: field(cx, Field::Single, "Pull request title"),
            description: field(cx, Field::Multi, "Description · Markdown"),
            creating: false,
            confirm: None,
            file: None,
            lines: Arc::default(),
            split: false,
            start: None,
            anchor: None,
            reply: None,
            viewed: HashSet::new(),
        }
    }
    fn details(&self) -> Option<&Pull> {
        match &self.response.as_ref()?.content {
            Content::Detail(p, ..) => Some(p),
            _ => None,
        }
    }
    fn select(&mut self, index: usize) {
        if let Some(Content::Detail(_, _, _, files)) = self.response.as_ref().map(|r| &r.content)
            && files.get(index).is_some()
        {
            self.file = Some(index);
            self.start = None;
            self.anchor = None;
            self.reply = None;
            self.lines = self
                .response
                .as_ref()
                .and_then(|v| v.patches.get(index))
                .cloned()
                .unwrap_or_default()
        }
    }
    fn reset_editor(&mut self, cx: &mut Context<Shell>) {
        self.message = field(cx, Field::Multi, "Write a comment or review summary");
        self.reply = None;
        self.anchor = None;
        self.start = None;
    }
}
fn note(t: Theme, text: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(text.into())
}
fn link(
    t: Theme,
    key: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Shell>,
    f: impl Fn(&mut Board) + 'static,
) -> Stateful<Div> {
    action(
        t,
        key,
        cx.listener(move |s, _, _, cx| {
            if let Some(b) = &mut s.accounts.pulls {
                f(b);
                cx.notify()
            }
        }),
    )
    .child(label.into())
}
fn fetch(
    t: Theme,
    key: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Shell>,
    q: Query,
) -> Stateful<Div> {
    action(
        t,
        key,
        cx.listener(move |s, _, w, cx| {
            w.focus(&s.accounts.focus, cx);
            s.pull_job(q.clone(), cx)
        }),
    )
    .child(label.into())
}
impl Shell {
    pub(super) fn issue_pull(
        &mut self,
        p: Project,
        number: u64,
        head: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.account_page(Page::Pulls, w, cx);
        let mut b = Board::new(p, cx);
        b.creating = true;
        b.head.update(cx, |v, cx| v.set_value(&head, w, cx));
        b.title.update(cx, |v, cx| {
            v.set_value(&format!("Work on issue #{number}"), w, cx)
        });
        b.description.update(cx, |v, cx| {
            v.set_value(&format!("Related to #{number}"), w, cx)
        });
        self.accounts.pulls = Some(b);
        cx.notify()
    }
    pub(crate) fn stack_pull(
        &mut self,
        p: Project,
        r: Revision,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(Overlay::Accounts, w, cx);
        self.account_page(Page::Pulls, w, cx);
        self.accounts.pulls = Some(Board::new(p, cx));
        self.pull_job(Query::Detail(r.number, Some(r), Section::Overview, 1), cx)
    }
    pub(super) fn open_pulls(&mut self, p: Project, w: &mut Window, cx: &mut Context<Self>) {
        self.account_page(Page::Pulls, w, cx);
        self.accounts.pulls = Some(Board::new(p, cx));
        self.pull_job(Query::List(Filter::Open, 1), cx)
    }
    pub(crate) fn pull_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let a = &mut self.accounts;
        let Some(b) = a.pulls.as_mut() else {
            return false;
        };
        if a.job.is_some() {
            return false;
        }
        if key == "escape" {
            if b.confirm.take().is_some() {
                cx.notify();
                return true;
            }
            if !a.focus.is_focused(w) {
                w.focus(&a.focus, cx);
                return true;
            }
            return false;
        }
        if !a.focus.is_focused(w) || b.confirm.is_some() || b.creating {
            return false;
        }
        if let Some(p) = b.details() {
            let section = match key {
                "o" => Section::Overview,
                "c" => Section::Conversation,
                "f" => Section::Files,
                "r" => Section::Reviews,
                "i" => Section::Threads,
                "k" => Section::Commits,
                "j" | "up" | "down" => {
                    let index = if key == "up" {
                        b.file.unwrap_or(0).saturating_sub(1)
                    } else {
                        b.file.map_or(0, |i| i + 1)
                    };
                    b.select(index);
                    cx.notify();
                    return true;
                }
                "m" => {
                    w.focus(&b.message.focus_handle(cx), cx);
                    return true;
                }
                _ => return false,
            };
            let q = Query::Detail(p.number, Some(p.revision()), section, 1);
            self.pull_job(q, cx);
            true
        } else if key == "/"
            && matches!(
                b.response.as_ref().map(|v| &v.content),
                Some(Content::List(_))
            )
        {
            w.focus(&b.search.focus_handle(cx), cx);
            true
        } else {
            false
        }
    }
    fn pull_job(&mut self, q: Query, cx: &mut Context<Self>) {
        let a = &mut self.accounts;
        if a.job.is_some() {
            return;
        }
        let Some(b) = a.pulls.as_mut() else { return };
        let p = b.project.clone();
        b.confirm = None;
        a.generation += 1;
        let generation = a.generation;
        let c = Cancel::default();
        a.job = Some(c.clone());
        a.error = None;
        a.notice = None;
        let request = q.clone();
        let task = cx.background_spawn(async move {
            let storage = flux_core::Storage::discover().map_err(|_| flux_auth::Error::Metadata)?;
            Service::new(storage.accounts_path()).pull(&p, request, &c)
        });
        cx.spawn(async move|weak,cx|{
 let result=task.await;
 let _=weak.update_in(cx,|s,w,cx|{
 let a=&mut s.accounts;if a.generation!=generation{return}
 let Some(b)=a.pulls.as_mut()else{return};
 a.job=None;cx.notify();
 let response=match result{Ok(v)=>v,Err(e)=>{a.error=Some(e);return}};
 match &response.content{
 Content::Confirmed(_)=>{
 match q{
 Query::Save(..)|Query::Delete(..)=>{
 if let Some(old)=&mut b.response{old.saved=response.saved;}
 a.notice=Some("Local draft updated.");return
 }
 _=>{b.reset_editor(cx);b.creating=false;b.response=None;a.notice=Some("GitHub confirmed the request. Reload to see the current state.");}
 }
 b.page=1;
 }
 Content::List(_)=>{if let Query::List(filter,page)=q{b.filter=filter;b.page=page}b.creating=false;b.description.update(cx,|v,cx|v.clear(w,cx));b.title.update(cx,|v,cx|v.clear(w,cx));b.head.update(cx,|v,cx|v.clear(w,cx));b.reset_editor(cx);b.viewed.clear()}
 Content::Detail(p,..)=>{
 if b.details().is_none_or(|old|old.revision()!=p.revision()){b.reset_editor(cx);b.viewed.clear()}
 if let Query::Detail(_,_,_,page)=q{b.page=page}
 }
 Content::Prepared(_)=>b.creating=false,
 }
 b.file=None;b.lines=Arc::default();b.start=None;b.response=Some(response)
 });}).detach();
        cx.notify()
    }
    pub(super) fn pull_dialog(&self, b: &Board, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let a = &self.accounts;
        let p = &b.project;
        let list = fetch(
            t,
            "all-pulls",
            "‹ Pull requests",
            cx,
            Query::List(b.filter, 1),
        );
        let mut body = column().gap(SM);
        if a.job.is_some() {
            body = body.child("Checking GitHub…")
        } else if let Some(q) = &b.confirm {
            let label = match q {
                Query::Send(_, intent, ..) => intent.label(),
                Query::Delete(_) => "Delete local draft",
                Query::Create(_) => "Create pull request",
                _ => "Confirm",
            };
            body = body.child(header(t, "Confirm operation")).child(label);
            if let Some(p) = b.details() {
                body = body
                    .child(format!("#{}   {}", p.number, clean(&p.title, 256)))
                    .child(note(
                        t,
                        format!(
                            "{} → {}  ·  {}",
                            clean(&p.head.branch, 128),
                            clean(&p.base.branch, 128),
                            p.head.sha
                        ),
                    ))
            }
            if let Query::Send(_, intent, text, anchor) = q {
                if *intent == Intent::Merge {
                    if let Some(p) = b.details() {
                        body=body.child(format!("Base {} at {}",b.project.name,p.base.sha)).child("GitHub reported clean mergeability and user write access. Required checks and reviews are not fully visible here.")
                    }
                    body=body.child("Merge commit with GitHub defaults. Check reviews and checks first. GitHub enforces branch rules. Local branches stay unchanged.")
                }
                if let Some(a) = anchor {
                    body = body.child(anchor_label(a))
                }
                if let Intent::Reply(id) = intent {
                    body = body.child(format!("Reply to comment {id}"))
                }
                body = body.child(clean(text, 32000)).child(note(
                    t,
                    "Only this operation will be submitted. Saved drafts remain local.",
                ))
            }
            body = body.child(
                row()
                    .gap(SM)
                    .child(link(t, "cancel-op", "Cancel", cx, |b| b.confirm = None))
                    .child(fetch(t, "confirm-op", label, cx, q.clone())),
            )
        } else if b.creating {
            let query = Query::Prepare(
                b.base.read(cx).value().into(),
                b.head.read(cx).value().into(),
                b.title.read(cx).value().into(),
                b.description.read(cx).value().into(),
            );
            body=body.child(header(t,"New pull request"))
                .child("Use two published branches in this repository. Publish a local branch separately in F4.")
                .child(b.base.clone()).child(b.head.clone()).child(b.title.clone()).child(b.description.clone())
                .child(note(t,"A reference like Related to #4 leaves the issue open. Closing keywords can close issues after merge."))
                .child(row().gap(SM).child(list).child(fetch(t,"prepare","Compare branches",cx,query)))
        } else {
            match b.response.as_ref().map(|v| &v.content) {
                None => body = body.child(list),
                Some(Content::Prepared(plan)) => {
                    body = body
                        .child(header(t, "Review new pull request"))
                        .child(clean(&plan.title, 256))
                        .child(clean(&plan.description, 32000))
                        .child(format!("{}   {}", plan.head, plan.from))
                        .child(format!("Into {}   {}", plan.base, plan.to))
                        .child("Open immediately. No local push or checkout.")
                        .child(
                            row()
                                .child(list)
                                .child(link(t, "edit-pr", "Edit", cx, |b| b.creating = true))
                                .child(fetch(
                                    t,
                                    "new-pr",
                                    "Create pull request",
                                    cx,
                                    Query::Create(plan.clone()),
                                )),
                        )
                }
                Some(Content::Confirmed(n)) => {
                    body = body.child(list).child(fetch(
                        t,
                        "load-pr",
                        format!("View #{n}"),
                        cx,
                        Query::Detail(*n, None, Section::Overview, 1),
                    ))
                }
                Some(Content::List(rows)) => {
                    let mut bar = row().gap(SM);
                    for (label, f) in [
                        ("Open", Filter::Open),
                        ("Closed", Filter::Closed),
                        ("All", Filter::All),
                    ] {
                        bar = bar.child(
                            fetch(t, label, label, cx, Query::List(f, 1))
                                .when(f == b.filter, |e| e.text_color(t.accent)),
                        )
                    }
                    body = body
                        .child(bar.child(spacer()).child(link(
                            t,
                            "create-pr",
                            "New pull request…",
                            cx,
                            |b| b.creating = true,
                        )))
                        .child(b.search.clone());
                    let term = b.search.read(cx).value().to_lowercase();
                    let mut count = 0;
                    for (i, r) in rows.iter().enumerate() {
                        let author = r.user.as_ref().map_or("deleted", |v| &v.login);
                        let text = format!("#{}   {}", r.number, clean(&r.title, 256));
                        if !format!("{text} {author}").to_lowercase().contains(&term) {
                            continue;
                        }
                        count += 1;
                        body = body.child(
                            fetch(
                                t,
                                ("pull", i),
                                r.status(),
                                cx,
                                Query::Detail(r.number, None, Section::Overview, 1),
                            )
                            .w_full()
                            .gap(MD)
                            .child(div().flex_1().truncate().child(text))
                            .child(note(t, clean(author, 60))),
                        )
                    }
                    if count == 0 {
                        body = body.child("No matching pull requests on this page.")
                    }
                    body = body.child(pager(b, t, cx, |page| Query::List(b.filter, page)))
                }
                Some(Content::Detail(pull, section, items, files)) => {
                    let n = pull.number;
                    let rev = pull.revision();
                    let url = format!("https://github.com/{}/pull/{n}", p.name);
                    body = body
                        .child(
                            row()
                                .gap(SM)
                                .child(list)
                                .child(badge(t, pull.status()))
                                .child(spacer())
                                .child(fetch(
                                    t,
                                    "refresh-pr",
                                    "Refresh",
                                    cx,
                                    Query::Detail(n, None, Section::Overview, 1),
                                ))
                                .child(
                                    action(t, "github", move |_, _, cx| cx.open_url(&url))
                                        .child("Open on GitHub"),
                                ),
                        )
                        .child(
                            div()
                                .typeface(Type::Heading)
                                .child(format!("#{n}   {}", clean(&pull.title, 256))),
                        )
                        .child(note(
                            t,
                            format!(
                                "{} : {} → {}   ·   {}",
                                pull.head
                                    .repo
                                    .as_ref()
                                    .map_or("Deleted fork".into(), |r| clean(&r.full_name, 120)),
                                clean(&pull.head.branch, 80),
                                clean(&pull.base.branch, 80),
                                rev.head
                            ),
                        ));
                    let mut tabs = row().flex_wrap().gap(XS);
                    for (label, tab) in [
                        ("Overview", Section::Overview),
                        ("Conversation", Section::Conversation),
                        ("Reviews", Section::Reviews),
                        ("Inline", Section::Threads),
                        ("Commits", Section::Commits),
                        ("Files", Section::Files),
                        ("Checks", Section::Checks),
                        ("Statuses", Section::Statuses),
                    ] {
                        tabs = tabs.child(
                            fetch(
                                t,
                                label,
                                label,
                                cx,
                                Query::Detail(n, Some(rev.clone()), tab, 1),
                            )
                            .when(tab == *section, |e| e.text_color(t.accent)),
                        )
                    }
                    body = body.child(tabs).child(divider(t));
                    if *section == Section::Checks {
                        let project = p.clone();
                        let sha = rev.head.clone();
                        body = body.child(
                            action(
                                t,
                                "pr-actions",
                                cx.listener(move |s, _, w, cx| {
                                    s.open_delivery(
                                        project.clone(),
                                        flux_auth::delivery::Route::Runs(None, Some(sha.clone())),
                                        w,
                                        cx,
                                    )
                                }),
                            )
                            .child("Find Actions runs for this head →"),
                        );
                    }
                    if *section == Section::Overview {
                        if rev.source == Some(p.repository)
                            && rev.repository == p.repository
                            && self
                                .lib
                                .data
                                .active
                                .and_then(|id| self.lib.data.entries.get(&id))
                                .is_some_and(|e| {
                                    e.hosted.values().any(|v| *v == (p.account, p.repository))
                                })
                            && let Some((_, snap)) = &self.repo.current
                            && snap
                                .metadata
                                .references
                                .iter()
                                .any(|r| r.target.0 == rev.head)
                        {
                            let active = snap.clone();
                            let origin =
                                crate::worktrees::Origin::Pull(rev.number, rev.head.clone());
                            body = body.child(
                                action(
                                    t,
                                    "pr-worktree",
                                    cx.listener(move |s, _, w, cx| {
                                        if s.repo.current.as_ref().is_some_and(|(_, v)| {
                                            std::sync::Arc::ptr_eq(v, &active)
                                        }) {
                                            s.worktrees(false, Some(origin.clone()), w, cx)
                                        }
                                    }),
                                )
                                .child("Review local head in detached worktree…"),
                            );
                        }
                        body=body.child(format!("Files {}   ·   Commits {}   ·   +{}   −{}",num(pull.changed_files),num(pull.commits),num(pull.additions),num(pull.deletions)))
 .child(note(t,format!("Base {}   ·   Merge state {}   ·   Review and check requirements may be incomplete",rev.base,clean(pull.mergeable_state.as_deref().unwrap_or("unknown"),40))))
 .child(clean(pull.body.as_deref().unwrap_or("No description"),8192))
                    } else {
                        if *section == Section::Files {
                            body = body.child(self.pull_files(b, files, t, cx))
                        } else if items.is_empty() {
                            body = body
                                .child("No entries returned. Missing checks do not imply success.")
                        }
                        for (i, item) in items.iter().enumerate() {
                            let user = item.user.as_ref().map_or("", |v| v.login.as_str());
                            let name = item
                                .name
                                .as_deref()
                                .or(item.context.as_deref())
                                .or(item.sha.as_deref())
                                .unwrap_or(user);
                            let state = item
                                .conclusion
                                .as_deref()
                                .or(item.status.as_deref())
                                .or(item.state.as_deref())
                                .unwrap_or("");
                            body = body.child(note(
                                t,
                                format!(
                                    "{}   {}   {}",
                                    clean(name, 180),
                                    clean(state, 48),
                                    item.id.map_or(String::new(), |id| format!("ID {id}"))
                                ),
                            ));
                            if let Some(path) = &item.path {
                                let location = if item.commit_id.as_ref() == Some(&rev.head)
                                    && item.line.is_some()
                                {
                                    format!(
                                        "{} {}",
                                        item.side.as_deref().unwrap_or("?"),
                                        num(item.line)
                                    )
                                } else {
                                    "Older or unavailable position".into()
                                };
                                body = body.child(format!(
                                    "{}   ·   {}{}",
                                    clean(path, 240),
                                    location,
                                    item.in_reply_to_id.map_or(String::new(), |id| format!(
                                        "   ·   Reply to {id}"
                                    ))
                                ));
                                if item.in_reply_to_id.is_none()
                                    && let Some(id) = item.id
                                {
                                    body = body.child(link(
                                        t,
                                        ("reply", i),
                                        "Reply…",
                                        cx,
                                        move |b| {
                                            b.reply = Some(id);
                                            b.anchor = None
                                        },
                                    ))
                                }
                            }
                            if let Some(text) = item
                                .body
                                .as_deref()
                                .or_else(|| item.commit.as_ref().map(|v| v.message.as_str()))
                            {
                                body = body.child(comment(t, text))
                            }
                            body = body.child(divider(t))
                        }
                        body = body.child(pager(b, t, cx, |page| {
                            Query::Detail(n, Some(rev.clone()), *section, page)
                        }))
                    }
                    body = body.child(self.pull_editor(b, pull, t, cx))
                }
            }
        }
        dialog(t, "Pull requests")
            .track_focus(&a.focus)
            .w(relative(0.88))
            .max_h(relative(0.92))
            .gap(SM)
            .child(
                row()
                    .gap(SM)
                    .child(Icon::Repository.draw(t.accent))
                    .child(div().truncate().child(format!(
                        "{}   ·   {}",
                        p.name,
                        a.login(p.account)
                    )))
                    .child(spacer())
                    .child(
                        action(t, "exit-pr", cx.listener(|s, _, w, cx| s.dismiss(w, cx)))
                            .child(if a.job.is_some() { "Cancel" } else { "Done" }),
                    ),
            )
            .when_some(a.error, |e, error| {
                e.child(div().text_color(t.error).child(error.message()))
            })
            .when_some(a.notice, |e, msg| e.child(note(t, msg)))
            .child(divider(t))
            .child(scroll("pr-content").flex_initial().child(body))
    }
    fn pull_files(&self, b: &Board, files: &[File], t: Theme, cx: &Context<Self>) -> Div {
        let mut body=column().gap(XS).child(note(t,"Provider patches · select two lines on one side for a range. GitHub may cap file lists."));
        for (i, file) in files.iter().enumerate() {
            let label = format!(
                "{}  {}  {}   +{} −{}",
                if b.viewed.contains(&file.filename) {
                    "✓"
                } else {
                    " "
                },
                clean(&file.status, 20),
                clean(&file.filename, 240),
                file.additions,
                file.deletions
            );
            body = body.child(
                link(t, ("file", i), label, cx, move |b| b.select(i))
                    .w_full()
                    .justify_start()
                    .when(b.file == Some(i), |e| e.text_color(t.accent)),
            )
        }
        if let Some(i) = b.file
            && let Some(file) = files.get(i)
        {
            let path = file.filename.clone();
            let split = b.split;
            let tools = row().gap(SM).child(link(
                t,
                "viewed",
                if b.viewed.contains(&path) {
                    "Mark unread"
                } else {
                    "Mark viewed"
                },
                cx,
                move |b| {
                    if !b.viewed.remove(&path) {
                        b.viewed.insert(path.clone());
                    }
                },
            ));
            if b.lines.rows.is_empty() {
                return body.child(tools).child(
                    "Binary, absent, incomplete or oversized patch. Inline comments disabled.",
                );
            }
            let patch = b.lines.clone();
            let view = cx.weak_entity();
            let selected = b.anchor.clone();
            body = body.child(tools.child(link(
                t,
                "layout",
                if split { "Unified" } else { "Side by side" },
                cx,
                |b| b.split = !b.split,
            )));
            let len = if split {
                patch.split.len()
            } else {
                patch.rows.len()
            };
            let list = uniform_list("hosted-lines", len, move |range, _, _| {
                let cell = |at: Option<usize>, left: bool| {
                    let Some(index) = at else {
                        return div().flex_1().into_any_element();
                    };
                    let line = &patch.rows[index];
                    let view = view.clone();
                    let side = match line.text.as_bytes().first() {
                        Some(b'+') => Some(true),
                        Some(b'-') => Some(false),
                        _ => None,
                    };
                    let (bg, fg, _) = crate::review::line_style(t, side);
                    let hit = selected.as_ref().is_some_and(|v| {
                        v.right == line.right && (v.start..=v.end).contains(&line.number)
                    });
                    let number = if left && line.right {
                        line.old
                    } else {
                        line.number
                    };
                    row().id((if left{"before"}else{"after"},index)).h(LINE).flex_1().min_w_0().bg(bg).typeface(Type::Code).gap(SM)
                    .child(div().w(px(GUTTER)).text_color(if hit{t.accent}else{fg}).child(if number==0{String::new()}else{format!("{}{}",if hit{"›"}else{""},number)}))
                    .child(div().flex_1().truncate().child(line.text.clone()))
                    .when(number!=0&&(!left||!line.right),|e|e.cursor_pointer().on_click(move|_,_,cx|{
                        let _=view.update(cx,|s,cx|{
                            let Some(b)=&mut s.accounts.pulls else{return};
                            if let Some(Content::Detail(_,_,_,files))=b.response.as_ref().map(|v|&v.content)&&let Some(file)=files.get(i){
                                let start=b.start.take().unwrap_or_else(||{b.start=Some(index);index});
                                b.anchor=file.selection(&b.lines.rows,b.page,start.min(index),start.max(index));
                                b.reply=None;
                                s.accounts.notice=b.anchor.is_none().then_some("Select contiguous lines on one side within a single hunk.");
                                cx.notify()
                            }
                        });
                    })).into_any_element()
                };
                range
                    .map(|at| {
                        if split {
                            let [a, b] = patch.split[at];
                            row().w_full().child(cell(a, true)).child(cell(b, false))
                        } else {
                            row().w_full().child(cell(Some(at), false))
                        }
                    })
                    .collect::<Vec<_>>()
            });
            body = body.child(list.h(LINE * len.min(12) as f32).w_full())
        }
        body
    }
    fn pull_editor(&self, b: &Board, p: &Pull, t: Theme, cx: &Context<Self>) -> Div {
        let rev = p.revision();
        let mut view = column().gap(XS).child(divider(t));
        if let Some(d) = b.response.as_ref().and_then(|v| v.saved.as_ref()) {
            let stale = d.revision != rev;
            let mut bar = row().gap(SM).child(note(
                t,
                if stale {
                    "Older draft · cannot submit"
                } else {
                    "Saved local draft"
                },
            ));
            if !stale {
                let draft = d.clone();
                bar = bar.child(
                    action(
                        t,
                        "load-draft",
                        cx.listener(move |s, _, w, cx| {
                            if let Some(b) = &mut s.accounts.pulls {
                                b.message
                                    .update(cx, |f, cx| f.set_value(&draft.body, w, cx));
                                b.anchor = draft.anchor.clone();
                                b.reply = None;
                                cx.notify()
                            }
                        }),
                    )
                    .child("Restore"),
                )
            } else {
                view = view.child(clean(&d.body, 4096))
            }
            let r = rev.clone();
            view = view.child(bar.child(link(t, "delete-draft", "Delete…", cx, move |b| {
                b.confirm = Some(Query::Delete(r.clone()))
            })))
        }
        if p.merged_at.is_some() {
            return view.child("Merged on GitHub. Use F4 to review local synchronization.");
        }
        let mut actions = row().gap(XS).flex_wrap();
        let text = b.message.read(cx).value().to_owned();
        if p.state == "open" {
            if let Some(anchor) = &b.anchor {
                view = view.child(anchor_label(anchor))
            }
            if let Some(id) = b.reply {
                view = view.child(format!("Reply to {id}"))
            }
            view = view.child(b.message.clone());
            if b.reply.is_none() {
                actions = actions.child(fetch(
                    t,
                    "save",
                    "Save draft",
                    cx,
                    Query::Save(
                        rev.clone(),
                        Draft {
                            revision: rev.clone(),
                            body: text.clone(),
                            anchor: b.anchor.clone(),
                            updated: 0,
                        },
                    ),
                ))
            }
        }
        let intents = if p.state == "closed" {
            vec![Intent::Reopen]
        } else if let Some(id) = b.reply {
            vec![Intent::Reply(id)]
        } else if b.anchor.is_some() {
            vec![Intent::Inline]
        } else {
            let mut v = vec![Intent::Comment, Intent::Review, Intent::Close];
            if p.user.as_ref().is_some_and(|u| u.id != b.project.account) {
                v.extend([Intent::Approve, Intent::Changes])
            }
            if b.response.as_ref().is_some_and(|v| v.merge_enabled) {
                v.push(Intent::Merge)
            }
            v
        };
        for intent in intents {
            let label = intent.label();
            let r = rev.clone();
            actions = actions.child(
                action(
                    t,
                    label,
                    cx.listener(move |s, _, _, cx| {
                        if let Some(b) = &mut s.accounts.pulls {
                            let msg =
                                if matches!(intent, Intent::Close | Intent::Reopen | Intent::Merge)
                                {
                                    String::new()
                                } else {
                                    b.message.read(cx).value().into()
                                };
                            b.confirm = Some(Query::Send(r.clone(), intent, msg, b.anchor.clone()));
                            cx.notify()
                        }
                    }),
                )
                .child(label),
            )
        }
        if b.anchor.is_some() || b.reply.is_some() {
            actions = actions.child(link(t, "reset-position", "Clear target", cx, |b| {
                b.anchor = None;
                b.reply = None;
                b.start = None
            }))
        }
        view.child(actions)
    }
}
fn anchor_label(a: &Anchor) -> String {
    format!(
        "{}   {}  {}–{}",
        clean(&a.path, 256),
        if a.right { "RIGHT" } else { "LEFT" },
        a.start,
        a.end
    )
}
fn num(n: Option<u32>) -> String {
    n.map_or_else(|| "?".into(), |v| v.to_string())
}
fn pager(b: &Board, t: Theme, cx: &Context<Shell>, q: impl Fn(u16) -> Query) -> Div {
    if b.page == 1 && !b.response.as_ref().is_some_and(|v| v.next) {
        return div().h_0();
    }
    row()
        .gap(SM)
        .when(b.page > 1, |e| {
            e.child(fetch(t, "prev", "Previous", cx, q(b.page - 1)))
        })
        .child(note(t, format!("Page {}", b.page)))
        .when(
            b.page < u16::MAX && b.response.as_ref().is_some_and(|v| v.next),
            |e| e.child(fetch(t, "next", "Next", cx, q(b.page + 1))),
        )
}
fn comment(t: Theme, text: &str) -> Div {
    let mut view = column().gap(XS);
    let text = clean(text, 8192);
    if let Some((before, rest)) = text.split_once("```suggestion\n")
        && let Some((code, after)) = rest.split_once("\n```")
    {
        view = view
            .child(before.to_string())
            .child(note(t, "Suggested change · read only"))
            .child(
                div()
                    .bg(t.git.added_line)
                    .typeface(Type::Code)
                    .child(code.to_string()),
            )
            .child(after.to_string())
    } else {
        view = view.child(text)
    }
    view
}

#[cfg(test)]
mod tests {
    use super::{Board, Content, Overlay, Page, Project, Response, Shell, Theme};
    use gpui::{Focusable, TestAppContext};
    #[gpui::test]
    fn review_focus_and_cancellation(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(crate::Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.update(|w, cx| {
            shell.update(cx, |s, cx| {
                s.open(Overlay::Accounts, w, cx);
                s.account_page(Page::Pulls, w, cx);
                let mut b = Board::new(
                    Project {
                        account: 1,
                        repository: 2,
                        name: "example/demo".into(),
                    },
                    cx,
                );
                b.response = Some(Response {
                    content: Content::List(vec![]),
                    next: false,
                    merge_enabled: false,
                    patches: vec![],
                    saved: None,
                });
                s.accounts.pulls = Some(b);
                assert!(s.pull_key("/", w, cx));
                assert!(
                    s.accounts
                        .pulls
                        .as_ref()
                        .unwrap()
                        .search
                        .focus_handle(cx)
                        .is_focused(w)
                );
                assert!(s.pull_key("escape", w, cx));
            })
        });
        cx.simulate_keystrokes("escape");
        cx.update(|_, cx| assert!(shell.read(cx).accounts.pulls.is_none()));
    }
}
