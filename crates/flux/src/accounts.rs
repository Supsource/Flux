//! Account settings, explicit selection and GitHub repository picker.
mod collaboration;
mod delivery;
mod pulls;
use crate::{
    library,
    shell::{Overlay, Shell},
};
use flux_auth::{Accounts, Action, Publication, Repo, Service, Source};
use flux_git::Cancel;
use flux_ui::*;
use gpui::{prelude::*, *};
use std::time::Duration;

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Page {
    #[default]
    List,
    Pulls,
    Collaboration,
    Delivery,
    SignIn(Option<u64>),
    Disconnect(u64),
    Browse(u64, u16),
    Links(u64),
    Publish(u64),
    Review,
    Overview(u64, u16),
}

pub(crate) struct Panel {
    data: Accounts,
    pulls: Option<pulls::Board>,
    delivery: Option<delivery::Board>,
    collab: Option<collaboration::Board>,
    plan: Option<Publication>,
    name: Entity<Input>,
    page: Page,
    repos: Vec<Repo>,
    info: flux_auth::PageInfo,
    local: Option<(u64, String)>,
    search: Entity<Input>,
    job: Option<Cancel>,
    generation: u64,
    code: Option<String>,
    notice: Option<&'static str>,
    error: Option<flux_auth::Error>,
    focus: FocusHandle,
}
impl Panel {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let search =
            cx.new(|cx| Input::new(Field::Search, "Filter this page by owner or name", cx));
        cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify())
            .detach();
        Self {
            data: Accounts::default(),
            pulls: None,
            delivery: None,
            collab: None,
            plan: None,
            name: cx.new(|cx| Input::new(Field::Single, "New repository name", cx)),
            page: Page::List,
            repos: vec![],
            info: Default::default(),
            local: None,
            search,
            job: None,
            generation: 0,
            code: None,
            notice: None,
            error: None,
            focus: cx.focus_handle(),
        }
    }
    pub fn stop(&mut self) {
        if let Some(c) = self.job.take() {
            c.cancel()
        }
        self.generation += 1;
        self.code = None;
        self.repos.clear();
        self.pulls = None;
        self.delivery = None;
        self.collab = None;
        self.plan = None;
        self.info = Default::default();
        self.local = None;
        self.notice = None;
        self.error = None;
    }
    fn login(&self, id: u64) -> String {
        self.data
            .users
            .get(&id)
            .map(|a| format!("@{}", a.login))
            .unwrap_or_else(|| "Reconnect required".into())
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.stop()
    }
}

impl Shell {
    pub(crate) fn open_accounts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open(Overlay::Accounts, w, cx);
        w.focus(&self.accounts.focus, cx);
        self.account_job(Action::Load, cx)
    }
    fn account_page(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.accounts.stop();
        self.accounts.page = page;
        w.focus(&self.accounts.focus, cx);
        if matches!(page, Page::Publish(_)) {
            self.accounts.name.update(cx, |v, cx| v.clear(w, cx));
        }
        if let Page::Browse(id, n) = page {
            if n == 1 {
                self.accounts.search.update(cx, |f, cx| f.clear(w, cx));
            }
            self.account_job(Action::Browse(id, n), cx);
        }
        cx.notify()
    }
    fn account_job(&mut self, action: Action, cx: &mut Context<Self>) {
        let panel = &mut self.accounts;
        if panel.job.is_some() {
            return;
        }
        let fallback = match &action {
            Action::Browse(id, page)
                if panel.page == Page::Browse(*id, *page) && !panel.repos.is_empty() =>
            {
                Some((
                    std::mem::take(&mut panel.repos),
                    std::mem::take(&mut panel.info),
                ))
            }
            _ => None,
        };
        let local = if matches!(&action, Action::Remote(..)) {
            panel.local.take()
        } else {
            None
        };
        panel.stop();
        panel.local = local;
        let gen_id = panel.generation;
        let notice = match action {
            Action::Publish(_) => Some(
                "Repository identity verified. No local remote or push performed. Use F4 for remote review.",
            ),
            Action::Validate(_) => Some("Identity verified with GitHub."),
            Action::Remove(_) => Some("Disconnected locally. GitHub authorization remains active."),
            Action::Connect(_) => Some("GitHub account verified and saved."),
            _ => None,
        };
        if matches!(action, Action::Load) {
            panel.page = Page::List;
            panel.data = Accounts::default()
        }
        let c = Cancel::default();
        panel.job = Some(c.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let task = cx.background_spawn(async move {
            let storage = flux_core::Storage::discover().map_err(|_| flux_auth::Error::Metadata)?;
            Service::new(storage.accounts_path()).execute(action, &c, |code| {
                let _ = tx.send(code);
            })
        });
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                match rx.try_recv() {
                    Ok(code) => {
                        let _ = weak.update(cx, |s, cx| {
                            if s.accounts.generation == gen_id {
                                s.accounts.code = Some(code);
                                cx.notify()
                            }
                        });
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    _ => {}
                }
            }
            let result = task.await;
            let _ = weak.update(cx, |s, cx| {
                let panel = &mut s.accounts;
                if panel.generation != gen_id {
                    return;
                }
                panel.job = None;
                panel.code = None;
                match result {
                    Ok(reply) => {
                        panel.data = reply.accounts;
                        panel.repos = reply.repos;
                        panel.info = reply.page;
                        panel.notice = notice;
                        if !matches!(panel.page, Page::Browse(..) | Page::Overview(..)) {
                            panel.page = Page::List
                        }
                    }
                    Err(e) => {
 if matches!(e,flux_auth::Error::Timeout|flux_auth::Error::Network|flux_auth::Error::Rate|flux_auth::Error::Retry(_)) && let Some((rows,info))=fallback{
 panel.repos=rows;panel.info=info;
 panel.notice=Some("Cached page · may be stale. Opening a repository requires verification.");
 }
 panel.error=Some(e)
 },
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }

    fn bind_account(
        &mut self,
        repo: u64,
        remote: Option<String>,
        user: u64,
        cx: &mut Context<Self>,
    ) {
        if let Some(e) = self.lib.data.entries.get_mut(&repo) {
            if let Some(name) = remote {
                if e.remote_accounts.get(&name) == Some(&user) {
                    e.remote_accounts.remove(&name);
                } else {
                    e.remote_accounts.insert(name, user);
                }
            } else {
                e.github = (e.github != Some(user)).then_some(user)
            }
            self.persist(cx);
            cx.notify()
        }
    }

    fn pick_repo(&mut self, id: u64, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.accounts.repos.get(index) else {
            return;
        };
        let url = repo.url();
        let Some((_, folder)) = repo.full_name.split_once('/') else {
            return;
        };
        let name = folder.to_owned();
        let repo_id = repo.id;
        self.show(library::Panel::Clone, w, cx);
        self.lib.fields[0].update(cx, |f, cx| f.set_value(&name, w, cx));
        self.lib.fields[3].update(cx, |f, cx| f.set_value(&url, w, cx));
        self.lib.selected_account = Some((id, url, self.accounts.login(id), repo_id));
        w.focus(&self.lib.fields[1].focus_handle(cx), cx);
    }

    pub(crate) fn account_dialog(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let a = &self.accounts;
        if let Some(board) = &a.delivery {
            return self.delivery_dialog(board, t, cx);
        }
        if let Some(board) = &a.collab {
            return self.collab_dialog(board, t, cx);
        }
        if let Some(board) = &a.pulls {
            return self.pull_dialog(board, t, cx);
        }
        let page = |key: &'static str, label: &'static str, next: Page| {
            action(
                t,
                key,
                cx.listener(move |s, _, w, cx| s.account_page(next, w, cx)),
            )
            .child(label)
        };
        let note = |text: String| div().typeface(Type::Meta).text_color(t.subtle).child(text);
        let mut body = column().gap(MD);
        let mut title = "GitHub accounts".to_owned();
        if let Some(code) = &a.code {
            title = "Authorize Flux".into();
            body=body.child("Enter this temporary code at github.com/login/device.")
                .child(row().gap(SM).child(div().typeface(Type::Heading).text_color(t.accent).child(code.clone()))
                .child(action(t,"copy",cx.listener(|s,_,_,cx|{
                    if let Some(code)=&s.accounts.code{cx.write_to_clipboard(ClipboardItem::new_string(code.clone()))}
                })).child("Copy code")))
                .child(button(t,"browser",Variant::Primary,State::Enabled,|_,_,cx|cx.open_url(flux_auth::VERIFY)).child("Open GitHub in browser"))
                .child(note("Waiting for approval. Only enter a code you requested. Copy uses the system clipboard.".into()));
        } else if a.job.is_some() {
            body = body.child("Working…");
        } else {
            match a.page {
                Page::Delivery | Page::Pulls | Page::Collaboration => {}
                Page::List => {
                    body = body.child(
                        action(t, "notifications", |_, _, cx| {
                            cx.open_url("https://github.com/notifications")
                        })
                        .child("Open GitHub Notifications in browser ↗"),
                    );
                    if a.data.users.is_empty() {
                        body=body.child("No accounts connected").child(note("Connect to browse GitHub repositories. Local work, public URLs and SSH work independently.".into()));
                    }
                    for (&id, user) in &a.data.users {
                        let default = a.data.primary == Some(id);
                        let suggested = self
                            .lib
                            .data
                            .active
                            .and_then(|key| self.lib.data.entries.get(&key))
                            .and_then(|e| e.github)
                            == Some(id);
                        body = body
                            .child(
                                column()
                                    .id(("user", id))
                                    .gap(XS)
                                    .child(
                                        row()
                                            .gap(SM)
                                            .child(Icon::Account.draw(t.accent))
                                            .child(div().flex_1().truncate().child(format!(
                                                "{}   @{}",
                                                user.name.as_deref().unwrap_or("GitHub"),
                                                user.login
                                            )))
                                            .when(default, |e| {
                                                e.child(div().text_color(t.accent).child("Default"))
                                            })
                                            .when(!default, |e| {
                                                e.child(
                                                    action(
                                                        t,
                                                        "primary",
                                                        cx.listener(move |s, _, _, cx| {
                                                            s.account_job(Action::Default(id), cx)
                                                        }),
                                                    )
                                                    .child("Set default"),
                                                )
                                            }),
                                    )
                                    .child(note(format!(
                                        "GitHub.com  ·  Saved locally  ·  ID {id}{}",
                                        if suggested {
                                            "  ·  Current repository"
                                        } else {
                                            ""
                                        }
                                    )))
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .child(page("browse", "Browse", Page::Browse(id, 1)))
                                            .child(page("link", "Links", Page::Links(id)))
                                            .when(self.repo.current.is_some(), |e| {
                                                e.child(page(
                                                    "publish",
                                                    "Publish…",
                                                    Page::Publish(id),
                                                ))
                                            })
                                            .child(
                                                action(
                                                    t,
                                                    "check",
                                                    cx.listener(move |s, _, _, cx| {
                                                        s.account_job(Action::Validate(id), cx)
                                                    }),
                                                )
                                                .child("Verify"),
                                            )
                                            .child(page(
                                                "again",
                                                "Reconnect",
                                                Page::SignIn(Some(id)),
                                            ))
                                            .child(page("remove", "Remove", Page::Disconnect(id))),
                                    ),
                            )
                            .child(divider(t));
                    }
                    body = body
                        .child(
                            button(
                                t,
                                "add",
                                Variant::Primary,
                                State::Enabled,
                                cx.listener(|s, _, w, cx| {
                                    s.account_page(Page::SignIn(None), w, cx)
                                }),
                            )
                            .child("Connect GitHub account"),
                        )
                        .child(note(
                            "Account choices never change your Git commit identity.".into(),
                        ));
                }
                Page::SignIn(id) => {
                    title = id.map_or_else(
                        || "Connect GitHub".into(),
                        |id| format!("Reconnect {}", a.login(id)),
                    );
                    body=body.child("Approve access in your browser.")
                    .child(note("Flux uses a GitHub App to read your profile, repository metadata and contents. Write-enabled installations can also push commits. Install it only on repositories you want to browse and clone. Check the permissions on GitHub before approving.".into()))
                    .child(note("Credentials stay in the operating system’s secure store. You can cancel with Esc.".into()))
                    .child(button(t,"start",Variant::Primary,State::Enabled,cx.listener(move|s,_,_,cx|s.account_job(Action::Connect(id),cx))).child("Request device code"));
                }
                Page::Disconnect(id) => {
                    title = format!("Disconnect {}?", a.login(id));
                    body=body.child("Remove local credentials and account details. Repository links will require reconnection. Files are unchanged.")
                    .child(action(t,"revoke",|_,_,cx|cx.open_url("https://github.com/settings/apps/authorizations")).child("Manage authorization on GitHub"))
                    .child(button(t,"disconnect",Variant::Destructive,State::Enabled,cx.listener(move|s,_,_,cx|s.account_job(Action::Remove(id),cx))).child("Disconnect locally"));
                }
                Page::Links(id) => {
                    title = format!("Repository links  ·  {}", a.login(id));
                    body=body.child(note("Account choices apply to HTTPS. Select again to unlink. Verifying sends the fetch repository name to GitHub. Saved IDs are historical until checked again.".into()));
                    let mut linked = vec![];
                    for (&key, e) in &self.lib.data.entries {
                        let name = crate::repository::display(&e.name());
                        if e.github == Some(id) || e.remote_accounts.values().any(|v| *v == id) {
                            linked.push(name.clone())
                        }
                        if Some(key) != self.lib.data.active {
                            continue;
                        }
                        body = body.child(header(t, "Current repository"));
                        let binding =
                            |label: String, remote: Option<String>, current: Option<u64>| {
                                let fallback = remote.as_ref().and(e.github).or(a.data.primary);
                                let text = current.map_or_else(
                                    || {
                                        fallback.map_or_else(
                                            || "Unassigned".to_owned(),
                                            |v| format!("Inherit {}", a.login(v)),
                                        )
                                    },
                                    |v| a.login(v),
                                );
                                action(
                                    t,
                                    SharedString::from(label.clone()),
                                    cx.listener(move |s, _, _, cx| {
                                        s.bind_account(key, remote.clone(), id, cx)
                                    }),
                                )
                                .child(div().flex_1().truncate().child(label))
                                .child(text)
                            };
                        body = body.child(binding(format!("Repository · {name}"), None, e.github));
                        if let Some((_, snap)) = &self.repo.current {
                            for (i, remote) in snap.metadata.remotes.iter().enumerate() {
                                if let Ok(r) = std::str::from_utf8(&remote.name) {
                                    body = body.child(binding(
                                        format!("Remote · {}", crate::repository::display(r)),
                                        Some(r.to_owned()),
                                        e.remote_accounts.get(r).copied(),
                                    ));
                                    let name = r.to_string();
                                    let saved = e.hosted.get(r).copied();
                                    if let Some((account, number)) = saved {
                                        let remove = name.clone();
                                        if account == id {
                                            body = body.child(
                                                action(
                                                    t,
                                                    ("local-release", i),
                                                    cx.listener(move |s, _, w, cx| {
                                                        s.open_delivery(
                                                            flux_auth::pulls::Project {
                                                                account,
                                                                repository: number,
                                                                name: String::new(),
                                                            },
                                                            flux_auth::delivery::Route::Local,
                                                            w,
                                                            cx,
                                                        )
                                                    }),
                                                )
                                                .child("Local release draft"),
                                            );
                                            body = body.child(
                                                action(
                                                    t,
                                                    ("local-activity", i),
                                                    cx.listener(move |s, _, w, cx| {
                                                        s.open_collab(
                                                            flux_auth::pulls::Project {
                                                                account,
                                                                repository: number,
                                                                name: String::new(),
                                                            },
                                                            flux_auth::collaboration::Task::Local,
                                                            w,
                                                            cx,
                                                        )
                                                    }),
                                                )
                                                .child("Local activity and drafts"),
                                            )
                                        }
                                        body = body.child(
                                            row()
                                                .gap(SM)
                                                .child(note(format!(
                                                    "Saved ID {number} · {}",
                                                    a.login(account)
                                                )))
                                                .child(
                                                    action(
                                                        t,
                                                        ("unlink-id", i),
                                                        cx.listener(move |s, _, _, cx| {
                                                            if let Some(entry) =
                                                                s.lib.data.entries.get_mut(&key)
                                                            {
                                                                entry.hosted.remove(&remove);
                                                                s.persist(cx);
                                                                cx.notify()
                                                            }
                                                        }),
                                                    )
                                                    .child("Forget ID"),
                                                ),
                                        )
                                    }
                                    if saved.is_none_or(|(account, _)| account == id) {
                                        let snapshot = snap.clone();
                                        body = body.child(
                                            action(
                                                t,
                                                ("verify-host", i),
                                                cx.listener(move |s, _, w, cx| {
                                                    s.account_page(Page::Overview(id, 0), w, cx);
                                                    s.accounts.local = Some((key, name.clone()));
                                                    s.account_job(
                                                        Action::Remote(
                                                            id,
                                                            snapshot.clone(),
                                                            name.clone(),
                                                            saved.map(|v| v.1),
                                                        ),
                                                        cx,
                                                    )
                                                }),
                                            )
                                            .child("Verify fetch repository on GitHub"),
                                        )
                                    }
                                }
                            }
                        }
                    }
                    body =
                        body.child(header(t, "Linked repositories"))
                            .child(if linked.is_empty() {
                                "None".into()
                            } else {
                                linked.join(", ")
                            });
                }
                Page::Publish(id) => {
                    title = format!("Publish  ·  {}", a.login(id));
                    body=body.child("Create an empty personal GitHub repository").child(a.name.clone())
 .child(note("Choose visibility to review. You will configure a remote and push separately.".into()));
                    if let Some((_, snap)) = &self.repo.current
                        && matches!(snap.metadata.head, flux_git::Head::Attached(..))
                        && snap.metadata.operation.is_none()
                    {
                        let mut choices = row().gap(SM);
                        for (private, label) in [(true, "Review private"), (false, "Review public")]
                        {
                            let snapshot = snap.clone();
                            choices = choices.child(
                                action(
                                    t,
                                    label,
                                    cx.listener(move |s, _, w, cx| {
                                        let Some(user) = s.accounts.data.users.get(&id) else {
                                            return;
                                        };
                                        let plan = Publication {
                                            account: id,
                                            owner: user.login.clone(),
                                            name: s
                                                .accounts
                                                .name
                                                .read(cx)
                                                .value()
                                                .trim()
                                                .to_owned(),
                                            private,
                                            source: Source::Empty(snapshot.clone()),
                                        };
                                        if plan.destination().is_err() {
                                            s.accounts.error = Some(flux_auth::Error::Name);
                                            cx.notify();
                                            return;
                                        }
                                        s.account_page(Page::Review, w, cx);
                                        s.accounts.plan = Some(plan);
                                        cx.notify()
                                    }),
                                )
                                .child(label),
                            )
                        }
                        body = body.child(choices)
                    } else {
                        body = body.child("Select a committed branch without an active operation.")
                    }
                }
                Page::Review => {
                    title = "Review GitHub creation".into();
                    if let Some(plan) = &a.plan {
                        let plan = plan.clone();
                        body = body
                            .child(format!(
                                "{}  ·  Account {}",
                                a.login(plan.account),
                                plan.account
                            ))
                            .child(
                                div()
                                    .typeface(Type::Heading)
                                    .child(format!("github.com/{}/{}", plan.owner, plan.name)),
                            )
                            .child(if plan.private {
                                "Private · restricted access"
                            } else {
                                "Public · visible to everyone"
                            });
                        let label = match &plan.source {
                            Source::Empty(snapshot) => {
                                body = body.child(note(crate::repository::display(
                                    &snapshot.location.root.to_string_lossy(),
                                )));
                                if let flux_git::Head::Attached(b, commit) = &snapshot.metadata.head
                                {
                                    body = body
                                        .child(crate::repository::display(
                                            &String::from_utf8_lossy(&b.0),
                                        ))
                                        .child(note(commit.id.0.clone()))
                                }
                                body=body.child("Only an empty repository will be created. No files or commits will be uploaded. Configure a remote and push separately in F4.");
                                "Create empty repository"
                            }
                            Source::Fork { full_name, id } => {
                                body=body.child(format!("Fork {full_name} · ID {id}")).child("GitHub copies the public source. Availability may be delayed. No local files or remotes will change.");
                                "Create public fork"
                            }
                        };
                        body=body.child(note("Requires Repository creation write access. Forks also require Contents read. Check GitHub after interruption.".into()))
 .child(button(t,"submit-hosted",Variant::Primary,State::Enabled,cx.listener(move|s,_,w,cx|{
 if let Source::Empty(snapshot)=&plan.source && !s.repo.current.as_ref().is_some_and(|(_,current)|std::sync::Arc::ptr_eq(current,snapshot)){s.accounts.error=Some(flux_auth::Error::Destination);cx.notify();return}
 s.account_page(Page::Overview(plan.account,1),w,cx);
 s.account_job(Action::Publish(plan.clone()),cx)
 })).child(label))
                    }
                }
                Page::Overview(id, n) => {
                    title = format!("{}  ·  Repository", a.login(id));
                    if n > 0 {
                        body =
                            body.child(page("return-list", "‹ Repositories", Page::Browse(id, n)))
                    } else {
                        body =
                            body.child(page("return-links", "‹ Repository links", Page::Links(id)))
                    }
                    if let Some(r) = a.repos.first() {
                        let url = r.web();
                        let clone = r.url();
                        let number = r.id;
                        let project = flux_auth::pulls::Project {
                            account: id,
                            repository: number,
                            name: r.full_name.clone(),
                        };
                        body = body
                            .child(self.delivery_links(t, project.clone(), cx))
                            .child(self.collab_links(t, project.clone(), cx));
                        body = body.child(
                            action(
                                t,
                                "pulls",
                                cx.listener(move |s, _, w, cx| {
                                    s.open_pulls(project.clone(), w, cx)
                                }),
                            )
                            .child("Pull requests →"),
                        );
                        body = body
                            .child(
                                div()
                                    .typeface(Type::Heading)
                                    .truncate()
                                    .child(r.full_name.clone()),
                            )
                            .child(note(format!(
                                "{}  ·  {}  ·  ID {}{}",
                                r.visibility(),
                                if r.fork { "Fork" } else { "Repository" },
                                r.id,
                                if r.disabled {
                                    "  ·  Disabled"
                                } else if r.archived {
                                    "  ·  Archived"
                                } else {
                                    ""
                                }
                            )))
                            .when_some(r.description.clone(), |e, v| e.child(div().child(v)))
                            .child(divider(t))
                            .child(format!(
                                "Default branch   {}     ·     {}",
                                r.default_branch.as_deref().unwrap_or("Unknown"),
                                r.language.as_deref().unwrap_or("Language unknown")
                            ))
                            .child(note(format!(
                                "Updated   {}",
                                r.updated_at.as_deref().unwrap_or("Unknown")
                            )))
                            .when_some(r.parent.as_ref(), |e, p| {
                                e.child(note(format!("Forked from {}", p.full_name)))
                            })
                            .child(format!("User access   {}", r.access()))
                            .child(note(
                                "App installation and branch rules may restrict this access."
                                    .into(),
                            ))
                            .child(
                                row()
                                    .gap(SM)
                                    .when(cfg!(unix) && !r.disabled, |e| {
                                        e.child(
                                            button(
                                                t,
                                                "clone-hosted",
                                                Variant::Primary,
                                                State::Enabled,
                                                cx.listener(move |s, _, w, cx| {
                                                    s.pick_repo(id, 0, w, cx)
                                                }),
                                            )
                                            .child("Clone…"),
                                        )
                                    })
                                    .child(
                                        action(t, "web", move |_, _, cx| cx.open_url(&url))
                                            .child("Open GitHub"),
                                    )
                                    .child(
                                        action(t, "copy-url", move |_, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                clone.clone(),
                                            ))
                                        })
                                        .child("Copy HTTPS"),
                                    ),
                            );
                        if r.visibility() == "Public"
                            && !r.private
                            && r.owner.id != id
                            && !r.disabled
                            && let Some(user) = a.data.users.get(&id)
                            && let Some((_, name)) = r.full_name.split_once('/')
                        {
                            let plan = Publication {
                                account: id,
                                owner: user.login.clone(),
                                name: name.into(),
                                private: false,
                                source: Source::Fork {
                                    full_name: r.full_name.clone(),
                                    id: r.id,
                                },
                            };
                            body = body.child(
                                action(
                                    t,
                                    "review-fork",
                                    cx.listener(move |s, _, w, cx| {
                                        s.account_page(Page::Review, w, cx);
                                        s.accounts.plan = Some(plan.clone());
                                        cx.notify()
                                    }),
                                )
                                .child("Review public fork…"),
                            )
                        }
                        if let Some((key, remote)) = &a.local
                            && self.lib.data.active == Some(*key)
                        {
                            let key = *key;
                            let remote = remote.clone();
                            let label = crate::repository::display(&remote);
                            body = body.child(
                                action(
                                    t,
                                    "save-link",
                                    cx.listener(move |s, _, w, cx| {
                                        if s.lib.data.active == Some(key)
                                            && let Some(entry) = s.lib.data.entries.get_mut(&key)
                                        {
                                            entry.hosted.insert(remote.clone(), (id, number));
                                            s.persist(cx);
                                            s.account_page(Page::Links(id), w, cx)
                                        }
                                    }),
                                )
                                .child(format!("Save hosting identity · {}", label)),
                            )
                        }
                    }
                }
                Page::Browse(id, n) => {
                    title = format!("{}  ·  Repositories", a.login(id));
                    let q = a.search.read(cx).value().to_ascii_lowercase();
                    body = body.child(note(
                        "Filter this page · org:   owner:name   private:   fork:   archived:"
                            .into(),
                    ));
                    if let Some(left) = a.info.remaining {
                        body = body.child(note(format!("{left} core requests remaining")))
                    }
                    body = body.child(a.search.clone()).child(
                        row()
                            .gap(SM)
                            .when(n > 1, |e| {
                                e.child(page(
                                    "prev",
                                    "Previous",
                                    Page::Browse(id, n.saturating_sub(1)),
                                ))
                            })
                            .child(note(format!("Page {n}")))
                            .child(
                                action(
                                    t,
                                    "refresh-page",
                                    cx.listener(move |s, _, _, cx| {
                                        s.account_job(Action::Browse(id, n), cx)
                                    }),
                                )
                                .child("Refresh"),
                            )
                            .when(a.info.next && n < u16::MAX, |e| {
                                e.child(page("next", "Next", Page::Browse(id, n.saturating_add(1))))
                            }),
                    );
                    if !cfg!(unix) {
                        body =
                            body.child("Authenticated cloning currently requires macOS or Linux.")
                    }
                    if a.error.is_none() && !a.repos.iter().any(|r| r.matches(&q)) {
                        body = body.child("No repositories found on this page.")
                    }
                    let mut rows = column();
                    for (i, r) in a.repos.iter().enumerate().filter(|(_, r)| r.matches(&q)) {
                        let visibility = r.visibility();
                        rows = rows.child(
                            button(
                                t,
                                ("repo", i),
                                Variant::Ghost,
                                State::Enabled,
                                cx.listener(move |s, _, w, cx| {
                                    let Some(r) = s.accounts.repos.get(i) else {
                                        return;
                                    };
                                    let action =
                                        Action::Inspect(id, r.full_name.clone(), Some(r.id));
                                    s.account_page(Page::Overview(id, n), w, cx);
                                    s.account_job(action, cx)
                                }),
                            )
                            .child(Icon::Repository.draw(t.subtle))
                            .child(div().flex_1().truncate().child(r.full_name.clone()))
                            .when(r.archived, |e| e.child(note("Archived".into())))
                            .when(r.fork, |e| e.child(note("Fork".into())))
                            .child(note(visibility.into())),
                        );
                    }
                    body = body.child(rows);
                }
            }
        }
        let busy = a.job.is_some();
        dialog(t, "Accounts")
            .track_focus(&a.focus)
            .max_h(relative(0.9))
            .gap(MD)
            .child(
                row()
                    .gap(SM)
                    .child(Icon::Account.draw(t.accent))
                    .child(div().typeface(Type::Heading).truncate().child(title)),
            )
            .child(divider(t))
            .when_some(a.error, |el, e| {
                el.child(div().text_color(t.error).child(
                    if let flux_auth::Error::Retry(seconds) = e {
                        format!(
                            "GitHub rate limit reached. Wait {seconds} seconds before retrying."
                        )
                    } else {
                        e.message().into()
                    },
                ))
            })
            .when_some(a.notice, |el, msg| el.child(note(msg.into())))
            .child(scroll("account-content").flex_initial().child(body))
            .child(
                row()
                    .justify_between()
                    .when(!busy && a.page != Page::List, |e| {
                        e.child(page("back", "‹ Accounts", Page::List))
                    })
                    .child(
                        action(
                            t,
                            "close-accounts",
                            cx.listener(|s, _, w, cx| s.dismiss(w, cx)),
                        )
                        .child(if busy { "Cancel" } else { "Done" }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Cancel, Overlay, Page, Repo, Shell, Theme, library};
    use gpui::{Focusable, TestAppContext};
    #[gpui::test]
    fn cancellation_and_picker(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(crate::Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true);
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        let c = Cancel::default();
        cx.update(|w, cx| {
            shell.update(cx, |s, cx| {
                s.open(Overlay::Accounts, w, cx);
                s.account_page(Page::SignIn(None), w, cx);
                s.accounts.code = Some("DEMO-ONLY".into());
                s.accounts.job = Some(c.clone());
            })
        });
        cx.simulate_keystrokes("tab shift-tab escape");
        assert!(c.check().is_err());
        cx.update(|w, cx| {
            cx.set_global(Theme::new(false));
            shell.update(cx, |s, cx| {
                assert!(s.accounts.code.is_none() && s.overlay.is_none());
                s.open(Overlay::Accounts, w, cx);
                s.accounts.page = Page::Browse(2, 1);
                s.accounts.repos.push(Repo {
                    full_name: "demo/atlas".into(),
                    private: true,
                    ..Default::default()
                });
                s.pick_repo(2, 0, w, cx);
                assert!(s.overlay == Some(Overlay::Library(library::Panel::Clone)));
                assert!(s.lib.fields[1].focus_handle(cx).is_focused(w));
                assert_eq!(s.lib.fields[0].read(cx).value(), "atlas");
                assert_eq!(s.lib.selected_account.as_ref().unwrap().0, 2);
                s.show(library::Panel::Clone, w, cx);
                assert!(s.lib.selected_account.is_none());
            })
        })
    }
}
