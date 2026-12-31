//! Repository-scoped Issues, Discussions and local activity.
use super::pulls::field;
use super::*;
use flux_auth::{
    collaboration::{Comment, Draft, Filter, Kind, Operation, Screen, Task as Request, Topic},
    pulls::{Project, clean},
};
pub(super) struct Board {
    project: Project,
    screen: Option<Screen>,
    location: Request,
    editor: Option<Draft>,
    confirm: bool,
    title: Entity<Input>,
    text: Entity<Input>,
    search: Entity<Input>,
    revision: u64,
    discard: bool,
}
impl Board {
    fn new(project: Project, cx: &mut Context<Shell>) -> Self {
        Self {
            project,
            screen: None,
            location: Request::Local,
            editor: None,
            confirm: false,
            revision: 0,
            discard: false,
            title: field(cx, Field::Single, "Title"),
            text: field(cx, Field::Multi, "Message · Markdown"),
            search: field(
                cx,
                Field::Search,
                "Filter page · #number, author, label:name, assignee:name, category:name",
            ),
        }
    }
    fn edit(&mut self, d: Draft, w: &mut Window, cx: &mut Context<Shell>) {
        self.title.update(cx, |f, cx| f.set_value(&d.title, w, cx));
        self.text.update(cx, |f, cx| f.set_value(&d.body, w, cx));
        self.confirm = matches!(d.op, Operation::State(_) | Operation::Answer(..));
        if !self.confirm {
            let field = if matches!(d.op, Operation::New | Operation::Edit) {
                &self.title
            } else {
                &self.text
            };
            w.focus(&field.focus_handle(cx), cx)
        }
        self.editor = Some(d);
        cx.notify()
    }
    fn draft(&self, cx: &App) -> Option<Draft> {
        let mut d = self.editor.clone()?;
        if !self.confirm {
            d.title = self.title.read(cx).value().into();
            d.body = self.text.read(cx).value().into()
        }
        Some(d)
    }
}
fn note(t: Theme, s: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(s.into())
}
fn request(
    t: Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    q: Request,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    action(
        t,
        id,
        cx.listener(move |s, _, w, cx| {
            w.focus(&s.accounts.focus, cx);
            s.collab_job(q.clone(), cx)
        }),
    )
    .child(label.into())
}
fn change(
    t: Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Shell>,
    f: impl Fn(&mut Board, &mut Window, &mut Context<Shell>) + 'static,
) -> Stateful<Div> {
    action(
        t,
        id,
        cx.listener(move |s, _, w, cx| {
            if let Some(b) = &mut s.accounts.collab {
                f(b, w, cx);
                cx.notify()
            }
        }),
    )
    .child(label.into())
}
fn compose(
    t: Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Shell>,
    d: Draft,
) -> Stateful<Div> {
    change(t, id, label, cx, move |b, w, cx| b.edit(d.clone(), w, cx))
}
fn start(k: Kind) -> Request {
    Request::List(k, Filter::Open, 1, None)
}
fn open(topic: &Topic) -> Request {
    Request::Open(
        topic.key.kind,
        topic.key.number,
        Some(topic.key.node.clone()),
        1,
        None,
    )
}
fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Issue => "Issues",
        Kind::Discussion => "Discussions",
    }
}
fn markdown(t: Theme, s: &str) -> Div {
    let mut out = column().gap(XS);
    let mut code = false;
    let mut buffer = String::new();
    let flush = |out: Div, b: &mut String, code: bool| {
        if b.is_empty() {
            return out;
        }
        let text = std::mem::take(b);
        out.child(
            div()
                .when(code, |e| e.bg(t.background).typeface(Type::Code).p(SM))
                .child(text),
        )
    };
    for line in clean(s, 8192).lines().take(120) {
        if line.starts_with("```") {
            out = flush(out, &mut buffer, code);
            code = !code;
            continue;
        }
        if !code
            && line.starts_with('#')
            && let Some((prefix, title)) = line.split_once(' ')
            && prefix.chars().all(|c| c == '#')
        {
            out = flush(out, &mut buffer, false);
            out = out.child(div().typeface(Type::Heading).child(title.to_owned()));
            continue;
        }
        if !buffer.is_empty() {
            buffer.push('\n')
        }
        if !code && let Some(content) = line.strip_prefix("- ") {
            buffer.push_str("• ");
            buffer.push_str(content)
        } else {
            buffer.push_str(line)
        }
    }
    out = flush(out, &mut buffer, code);
    if s.len() > 8192 || s.lines().take(121).count() > 120 {
        out = out.child(note(t, "Bounded preview · open GitHub for full text"))
    }
    out
}
impl Shell {
    pub(super) fn collab_links(&self, t: Theme, p: Project, cx: &Context<Self>) -> Div {
        let mut tools = row().gap(XS);
        for (label, q) in [
            ("Issues", start(Kind::Issue)),
            ("Discussions", start(Kind::Discussion)),
            ("Local activity", Request::Local),
        ] {
            let p = p.clone();
            tools = tools.child(
                action(
                    t,
                    label,
                    cx.listener(move |s, _, w, cx| s.open_collab(p.clone(), q.clone(), w, cx)),
                )
                .child(label),
            )
        }
        tools
    }
    pub(crate) fn collab_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let a = &mut self.accounts;
        let Some(b) = a.collab.as_mut() else {
            return false;
        };
        if a.job.is_some() {
            return false;
        }
        if key == "escape" && !a.focus.is_focused(w) {
            w.focus(&a.focus, cx);
            return true;
        }
        if !a.focus.is_focused(w) || b.editor.is_some() {
            return false;
        }
        match (key, &b.screen) {
            ("/", Some(Screen::List(..))) => w.focus(&b.search.focus_handle(cx), cx),
            ("r", Some(Screen::Detail(t, _))) => {
                let q = open(t);
                self.collab_job(q, cx)
            }
            _ => return false,
        }
        true
    }
    pub(super) fn open_collab(
        &mut self,
        p: Project,
        q: Request,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.account_page(Page::Collaboration, w, cx);
        self.accounts.collab = Some(Board::new(p, cx));
        self.collab_job(q, cx)
    }
    fn collab_job(&mut self, q: Request, cx: &mut Context<Self>) {
        let a = &mut self.accounts;
        if a.job.is_some() {
            return;
        }
        let Some(b) = &a.collab else { return };
        let p = b.project.clone();
        a.generation += 1;
        let generation = a.generation;
        let c = Cancel::default();
        a.job = Some(c.clone());
        a.error = None;
        let job = q.clone();
        let initial = b.screen.is_none();
        let task = cx.background_spawn(async move {
            let store = flux_core::Storage::discover().map_err(|_| flux_auth::Error::Metadata)?;
            let service = Service::new(store.accounts_path());
            let stamp = if initial && !matches!(job, Request::Local) {
                match service.collaborate(&p, Request::Local, &c)? {
                    Screen::Local(a) if a.draft.is_none() => a.revision,
                    _ => 0,
                }
            } else {
                0
            };
            service.collaborate(&p, job, &c).map(|s| (s, stamp))
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update_in(cx, |s, w, cx| {
                let a = &mut s.accounts;
                if generation != a.generation {
                    return;
                }
                let Some(b) = &mut a.collab else { return };
                a.job = None;
                cx.notify();
                match result {
                    Err(e) => {
                        a.error = Some(e);
                        b.confirm = false;
                    }
                    Ok((screen, stamp)) => {
                        if initial {
                            b.revision = stamp;
                        }
                        if let Screen::Local(archive) = &screen {
                            b.revision = archive.revision
                        }
                        b.location = q;
                        b.editor = None;
                        b.confirm = false;
                        b.discard = false;
                        b.search.update(cx, |v, cx| v.clear(w, cx));
                        b.screen = Some(screen)
                    }
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn collab_dialog(
        &self,
        b: &Board,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let a = &self.accounts;
        let p = &b.project;
        let mut body = column().gap(SM);
        if a.job.is_some() {
            body = body.child("Working…")
        } else if let Some(d) = b.draft(cx) {
            body = body.child(self.editor(b, d, t, cx))
        } else {
            if !p.name.is_empty() {
                body = body
                    .child(
                        row()
                            .gap(SM)
                            .child(request(t, "issues", "Issues", start(Kind::Issue), cx))
                            .child(request(
                                t,
                                "discussions",
                                "Discussions",
                                start(Kind::Discussion),
                                cx,
                            ))
                            .child(request(t, "recent", "Local activity", Request::Local, cx))
                            .child(spacer())
                            .child(
                                action(t, "inbox", |_, _, cx| {
                                    cx.open_url("https://github.com/notifications")
                                })
                                .child("GitHub Notifications ↗"),
                            ),
                    )
                    .child(divider(t));
            }
            match &b.screen {
                Some(Screen::List(rows, next, categories)) => {
                    let Request::List(k, f, page, _) = b.location else {
                        return body_error(t);
                    };
                    let mut bar = row()
                        .flex_wrap()
                        .gap(XS)
                        .child(div().typeface(Type::Heading).child(kind(k)))
                        .child(spacer());
                    if k == Kind::Issue {
                        for (label, filter) in [
                            ("Open", Filter::Open),
                            ("Closed", Filter::Closed),
                            ("All", Filter::All),
                            ("Assigned to me", Filter::Assigned),
                            ("Created by me", Filter::Created),
                        ] {
                            bar = bar.child(
                                request(t, label, label, Request::List(k, filter, 1, None), cx)
                                    .when(f == filter, |e| e.text_color(t.accent)),
                            )
                        }
                        bar = bar.child(compose(t, "new", "New issue…", cx, Draft::new(k)))
                    }
                    body = body.child(bar);
                    if k == Kind::Discussion {
                        let mut options = row()
                            .flex_wrap()
                            .gap(XS)
                            .child(note(t, "New discussion in"));
                        for (i, (id, name)) in categories.iter().enumerate() {
                            let mut d = Draft::new(k);
                            d.category = Some(id.clone());
                            options =
                                options.child(compose(t, ("category", i), clean(name, 60), cx, d))
                        }
                        body = body.child(options)
                    }
                    if k == Kind::Issue {
                        body=body.child(note(t,"Account filters show open issues. Page filters also accept author:, milestone:, created: and updated: (YYYY-MM-DD)."));
                    }
                    body = body.child(b.search.clone());
                    let q = b.search.read(cx).value().to_lowercase();
                    let mut count = 0;
                    for (i, item) in rows.iter().enumerate().filter(|(_, v)| v.matches(&q)) {
                        count += 1;
                        let state = if item.closed { "Closed" } else { "Open" };
                        body = body.child(
                            request(
                                t,
                                ("topic", i),
                                format!("#{}", item.key.number),
                                open(item),
                                cx,
                            )
                            .w_full()
                            .gap(MD)
                            .child(div().flex_1().truncate().child(clean(&item.title, 180)))
                            .child(note(
                                t,
                                clean(item.category.as_deref().unwrap_or(&item.author), 50),
                            ))
                            .child(badge(t, state)),
                        )
                    }
                    if count == 0 {
                        body = body.child("No matching topics on this page.")
                    }
                    let mut nav = row().gap(SM).child(note(
                        t,
                        format!("Page {page} · updated order · page filter"),
                    ));
                    if page > 1 {
                        nav = nav.child(request(
                            t,
                            "previous",
                            "First",
                            Request::List(k, f, 1, None),
                            cx,
                        ))
                    }
                    if let Some(cursor) = next
                        && page < u16::MAX
                    {
                        nav = nav.child(request(
                            t,
                            "next",
                            "Next",
                            Request::List(k, f, page + 1, Some(cursor.clone())),
                            cx,
                        ))
                    }
                    body = body.child(nav)
                }
                Some(Screen::Detail(topic, next)) => {
                    body = body.child(self.topic(b, topic, t, cx));
                    if let Request::Open(k, n, id, page, _) = &b.location
                        && let Some(cursor) = next
                        && *page < u16::MAX
                    {
                        body = body.child(request(
                            t,
                            "more",
                            "Next comments",
                            Request::Open(*k, *n, id.clone(), page + 1, Some(cursor.clone())),
                            cx,
                        ))
                    }
                }
                Some(Screen::Verified(n)) => {
                    if let Request::Submit(d) = &b.location {
                        body = body
                            .child("GitHub confirmed the update. Saved drafts remain local.")
                            .child(request(
                                t,
                                "verify",
                                format!("Open #{n}"),
                                Request::Open(d.kind, *n, None, 1, None),
                                cx,
                            ))
                    }
                }
                Some(Screen::Local(archive)) => {
                    body = body.child(header(t, "Local activity")).child(note(
                        t,
                        "Cached excerpts on this device · may be stale · no unread status",
                    ));
                    if let Some(d) = &archive.draft {
                        let draft = d.clone();
                        body = body
                            .child(format!("Saved draft · {} · {}", kind(d.kind), d.op.label()))
                            .child(markdown(t, &d.body))
                            .child(
                                row()
                                    .gap(SM)
                                    .child(compose(t, "restore", "Restore draft", cx, draft))
                                    .child(change(t, "delete", "Delete…", cx, |b, _, _| {
                                        b.discard = true
                                    })),
                            );
                        if b.discard {
                            body = body.child(request(
                                t,
                                "discard",
                                "Confirm draft deletion",
                                Request::Discard(b.revision),
                                cx,
                            ))
                        }
                    }
                    if archive.recent.is_empty() {
                        body = body.child("No cached topics.")
                    } else {
                        body = body.child(request(
                            t,
                            "clear-excerpts",
                            "Clear cached topics on this device",
                            Request::ClearRecent,
                            cx,
                        ))
                    }
                    for (i, item) in archive.recent.iter().enumerate() {
                        let title = format!(
                            "{}  #{}  {}",
                            kind(item.key.kind),
                            item.key.number,
                            clean(&item.title, 180)
                        );
                        body = body
                            .child(divider(t))
                            .child(title)
                            .child(note(t, clean(&item.key.updated, 48)))
                            .child(markdown(t, &item.body));
                        let d = edit(item, Operation::Comment);
                        body = body.child(
                            row()
                                .child(compose(t, ("offline", i), "Draft comment", cx, d))
                                .when(!p.name.is_empty(), |e| {
                                    e.child(request(
                                        t,
                                        ("refresh", i),
                                        "Verify online",
                                        open(item),
                                        cx,
                                    ))
                                }),
                        )
                    }
                }
                None => {}
            }
        }
        let label = if p.name.is_empty() {
            format!("Repository ID {}", p.repository)
        } else {
            p.name.clone()
        };
        dialog(t, "Collaboration")
            .w(relative(0.82))
            .max_h(relative(0.9))
            .track_focus(&a.focus)
            .gap(SM)
            .child(
                row()
                    .gap(SM)
                    .child(Icon::Repository.draw(t.accent))
                    .child(
                        div()
                            .truncate()
                            .child(format!("{label}  ·  {}", a.login(p.account))),
                    )
                    .child(spacer())
                    .child(
                        action(t, "close", cx.listener(|s, _, w, cx| s.dismiss(w, cx)))
                            .child(if a.job.is_some() { "Cancel" } else { "Done" }),
                    ),
            )
            .when_some(a.error, |e, error| {
                e.child(div().text_color(t.error).child(error.message()))
            })
            .child(divider(t))
            .child(scroll("collab-scroll").flex_initial().child(body))
    }
    fn editor(&self, b: &Board, d: Draft, t: Theme, cx: &Context<Self>) -> Div {
        let mut body = column()
            .gap(SM)
            .child(div().typeface(Type::Heading).child(format!(
                "{}  ·  {} {}",
                kind(d.kind),
                d.op.label(),
                d.target
                    .as_ref()
                    .map_or(String::new(), |k| format!("#{}", k.number))
            )));
        if let Some(id) = &d.category {
            let category = match &b.screen {
                Some(Screen::List(_, _, cats)) => cats
                    .iter()
                    .find(|v| &v.0 == id)
                    .map(|v| v.1.as_str())
                    .unwrap_or(id),
                _ => id,
            };
            body = body.child(note(t, format!("Category · {}", clean(category, 120))))
        }
        let cancel = change(t, "cancel-edit", "Back", cx, |b, _, _| {
            if b.confirm
                && !matches!(
                    b.editor.as_ref().map(|v| &v.op),
                    Some(Operation::State(_) | Operation::Answer(..))
                )
            {
                b.confirm = false
            } else {
                b.confirm = false;
                b.editor = None
            }
        });
        if b.confirm {
            if let Some(k) = &d.target {
                body = body.child(note(
                    t,
                    format!("Reviewed version · {}", clean(&k.updated, 64)),
                ))
            }
            if let Operation::Reply(id) | Operation::Answer(id, _) | Operation::EditComment(id, _) =
                &d.op
            {
                body = body.child(note(t, format!("Comment · {}", clean(id, 150))))
            }
            if !d.title.is_empty() {
                body = body.child(clean(&d.title, 256))
            }
            body=body.child(div().child(clean(&d.body,32000))).child(note(t,"This sends a GitHub update. Permissions and the current version will be checked again."));
            if matches!(
                d.op,
                Operation::Labels | Operation::Assignees | Operation::Milestone
            ) && d.body.trim().is_empty()
            {
                body = body.child("This clears the current selection.")
            }
            return body.child(row().gap(SM).child(cancel).child(request(
                t,
                "send",
                d.op.label(),
                Request::Submit(d),
                cx,
            )));
        }
        if matches!(d.op, Operation::New | Operation::Edit) {
            body = body.child(b.title.clone())
        }
        let hint = match d.op {
            Operation::Labels | Operation::Assignees => {
                "Comma-separated names replace the full selection. Empty clears it."
            }
            Operation::Milestone => "Existing milestone number. Empty clears it.",
            _ => {
                "Markdown · save explicitly before leaving. One private local draft per repository and account."
            }
        };
        body = body.child(note(t, hint)).child(b.text.clone());
        let mut bar = row().gap(SM).child(cancel).child(request(
            t,
            "save",
            "Save draft",
            Request::Save(d, b.revision),
            cx,
        ));
        if !b.project.name.is_empty() {
            bar = bar.child(change(t, "preview", "Review update…", cx, |b, _, cx| {
                b.editor = b.draft(cx);
                b.confirm = true
            }))
        }
        body.child(bar)
    }
    fn topic(&self, b: &Board, item: &Topic, t: Theme, cx: &Context<Self>) -> Div {
        let k = &item.key;
        let p = &b.project;
        let segment = if k.kind == Kind::Issue {
            "issues"
        } else {
            "discussions"
        };
        let url = format!("https://github.com/{}/{segment}/{}", p.name, k.number);
        let mut body = column()
            .gap(SM)
            .child(
                row()
                    .gap(SM)
                    .child(badge(t, if item.closed { "Closed" } else { "Open" }))
                    .child(note(
                        t,
                        format!(
                            "#{}  ·  {}  ·  {}",
                            k.number,
                            clean(&item.author, 70),
                            clean(&k.updated, 48)
                        ),
                    ))
                    .child(spacer())
                    .child(request(t, "refresh", "Refresh", open(item), cx))
                    .child(
                        action(t, "web", move |_, _, cx| cx.open_url(&url)).child("Open GitHub ↗"),
                    ),
            )
            .child(div().typeface(Type::Heading).child(clean(&item.title, 256)))
            .child(markdown(t, &item.body));
        for n in references(&item.body) {
            let url = format!("https://github.com/{}/issues/{n}", p.name);
            body = body.child(
                action(t, format!("reference-{n}"), move |_, _, cx| {
                    cx.open_url(&url)
                })
                .child(format!("Open reference #{n} ↗")),
            );
        }
        if let Some(category) = &item.category {
            body = body.child(note(t, clean(category, 100)))
        }
        if k.kind == Kind::Issue {
            body = body.child(note(
                t,
                format!(
                    "Labels  {}     ·     Assigned  {}     ·     Milestone  {}",
                    summary(&item.labels),
                    summary(&item.assignees),
                    clean(item.milestone.as_deref().unwrap_or("None"), 120)
                ),
            ));
        }
        let mut tools = row().gap(XS).flex_wrap();
        if !item.locked && (k.kind == Kind::Issue || !item.closed) {
            for (label, op) in [("Comment", Operation::Comment), ("Edit", Operation::Edit)] {
                tools = tools.child(compose(t, label, label, cx, edit(item, op)))
            }
            if k.kind == Kind::Issue {
                for (label, op) in [
                    ("Labels", Operation::Labels),
                    ("Assignees", Operation::Assignees),
                    ("Milestone", Operation::Milestone),
                    ("State", Operation::State(!item.closed)),
                ] {
                    if op == Operation::Labels && item.labels.iter().any(|s| s.contains(',')) {
                        tools = tools.child(note(t, "Edit comma-containing labels on GitHub"));
                        continue;
                    }
                    tools = tools.child(compose(
                        t,
                        label,
                        if label == "State" { op.label() } else { label },
                        cx,
                        edit(item, op),
                    ))
                }
            }
        } else {
            tools = tools.child(note(t, "Read only"))
        }
        body = body.child(tools);
        if k.kind == Kind::Issue {
            let mut dev = row().gap(SM);
            if let Some((_, snap)) = &self.repo.current
                && self
                    .lib
                    .data
                    .active
                    .and_then(|id| self.lib.data.entries.get(&id))
                    .is_some_and(|entry| {
                        entry
                            .hosted
                            .values()
                            .any(|v| *v == (p.account, p.repository))
                    })
                && let Some(tip) = snap.metadata.head.commit()
            {
                let link = flux_core::branches::IssueLink {
                    account: p.account,
                    repository: p.repository,
                    number: k.number,
                    node: k.node.clone(),
                    original: tip.id.0.clone(),
                };
                let title = format!("{} · {}", p.name, clean(&item.title, 140));
                let name = item.suggestion();
                let origin = crate::worktrees::Origin::Issue(link.clone(), name.clone());
                let active = snap.clone();
                dev = dev.child(
                    action(
                        t,
                        "issue-worktree",
                        cx.listener(move |s, _, w, cx| {
                            if s.repo
                                .current
                                .as_ref()
                                .is_some_and(|(_, v)| std::sync::Arc::ptr_eq(v, &active))
                            {
                                s.worktrees(false, Some(origin.clone()), w, cx)
                            }
                        }),
                    )
                    .child("Create worktree…"),
                );
                let current = snap.clone();
                dev = dev.child(
                    action(
                        t,
                        "branch",
                        cx.listener(move |s, _, w, cx| {
                            if s.repo
                                .current
                                .as_ref()
                                .is_some_and(|(_, v)| std::sync::Arc::ptr_eq(v, &current))
                            {
                                s.issue_branch(link.clone(), title.clone(), name.clone(), w, cx)
                            }
                        }),
                    )
                    .child("Create local branch…"),
                )
            }
            let number = k.number;
            let head = self
                .issue_head(p.account, p.repository, &k.node)
                .unwrap_or_else(|| item.suggestion());
            let project = p.clone();
            dev = dev.child(
                action(
                    t,
                    "pull",
                    cx.listener(move |s, _, w, cx| {
                        s.issue_pull(project.clone(), number, head.clone(), w, cx)
                    }),
                )
                .child("Propose pull request…"),
            );
            body=body.child(dev).child(note(t,"Local links are Flux-only. Publish separately in F4. GitHub closing keywords may close an issue after merge."))
        }
        body = body.child(divider(t)).child(header(t, "Conversation"));
        if item.partial {
            body = body.child(note(
                t,
                "Partial conversation · additional replies may be available on GitHub.",
            ))
        }
        if item.comments.is_empty() {
            body = body.child(note(t, "No comments on this page."))
        }
        for (i, c) in item.comments.iter().enumerate() {
            body = body.child(self.comment_view(item, c, i, t, cx))
        }
        body
    }
    fn comment_view(
        &self,
        item: &Topic,
        c: &Comment,
        i: usize,
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        let mut bar = row().gap(SM).child(note(
            t,
            format!("{}   ·   {}", clean(&c.author, 80), clean(&c.updated, 64)),
        ));
        if c.answer {
            bar = bar.child(badge(t, "Accepted answer"))
        }
        if !item.locked && item.key.kind == Kind::Discussion && !item.closed && c.parent.is_none() {
            bar = bar.child(compose(
                t,
                ("reply", i),
                "Reply",
                cx,
                edit(item, Operation::Reply(c.id.clone())),
            ));
            if c.mark || c.unmark {
                let op = Operation::Answer(c.id.clone(), !c.unmark);
                bar = bar.child(compose(t, ("answer", i), op.label(), cx, edit(item, op)))
            }
        }
        if !item.locked
            && item.key.kind == Kind::Issue
            && self
                .accounts
                .collab
                .as_ref()
                .and_then(|b| self.accounts.data.users.get(&b.project.account))
                .is_some_and(|u| u.login == c.author)
        {
            let mut draft = edit(
                item,
                Operation::EditComment(c.id.clone(), c.updated.clone()),
            );
            draft.body = c.body.clone();
            bar = bar.child(compose(t, ("edit", i), "Edit comment", cx, draft))
        }
        column()
            .gap(XS)
            .when(c.parent.is_some(), |v| v.pl(XL))
            .child(bar)
            .child(markdown(t, &c.body))
            .child(divider(t))
    }
}
fn summary(values: &[String]) -> String {
    if values.is_empty() {
        "None".into()
    } else {
        clean(&values.join(", "), 180)
    }
}
fn edit(t: &Topic, op: Operation) -> Draft {
    let mut d = Draft::new(t.key.kind);
    d.target = Some(t.key.clone());
    match op {
        Operation::Edit => {
            d.title = t.title.clone();
            d.body = t.body.clone()
        }
        Operation::Labels => d.body = t.labels.join(", "),
        Operation::Milestone => {
            d.body = t
                .milestone_number
                .map(|n| n.to_string())
                .unwrap_or_default()
        }
        Operation::Assignees => d.body = t.assignees.join(", "),
        _ => (),
    }
    d.op = op;
    d
}
fn body_error(t: Theme) -> Stateful<Div> {
    dialog(t, "Unavailable").child("Refresh repository context.")
}

fn references(body: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut code = false;
    for line in body.lines().take(120) {
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code || line.contains('`') {
            continue;
        }
        for word in line.split_whitespace() {
            if let Some(n) = word
                .strip_prefix('#')
                .and_then(|s| s.trim_end_matches(['.', ',', ')']).parse::<u64>().ok())
                && n > 0
                && !out.contains(&n)
            {
                out.push(n);
                if out.len() == 3 {
                    return out;
                }
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::{Board, Overlay, Page, Project, Screen, Shell, Theme};
    use gpui::{Focusable, TestAppContext};
    #[gpui::test]
    fn collaboration_focus_and_cancellation(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(crate::Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.update(|w, cx| {
            shell.update(cx, |s, cx| {
                s.open(Overlay::Accounts, w, cx);
                s.account_page(Page::Collaboration, w, cx);
                let mut b = Board::new(
                    Project {
                        account: 1,
                        repository: 2,
                        name: "example/demo".into(),
                    },
                    cx,
                );
                b.location = super::start(super::Kind::Issue);
                b.screen = Some(Screen::List(vec![], None, vec![]));
                s.accounts.collab = Some(b);
                assert!(s.collab_key("/", w, cx));
                assert!(
                    s.accounts
                        .collab
                        .as_ref()
                        .unwrap()
                        .search
                        .focus_handle(cx)
                        .is_focused(w)
                );
                assert!(s.collab_key("escape", w, cx));
            })
        });
        cx.simulate_keystrokes("escape");
        cx.update(|_, cx| assert!(shell.read(cx).accounts.collab.is_none()));
    }
}
