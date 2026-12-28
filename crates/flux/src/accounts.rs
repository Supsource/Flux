//! Account settings, explicit selection and GitHub repository picker.
use crate::{
    library,
    shell::{Overlay, Shell},
};
use flux_auth::{Accounts, Action, Repo, Service};
use flux_git::Cancel;
use flux_ui::*;
use gpui::{prelude::*, *};
use std::time::Duration;

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Page {
    #[default]
    List,
    SignIn(Option<u64>),
    Disconnect(u64),
    Browse(u64, u16),
    Links(u64),
}

pub(crate) struct Panel {
    data: Accounts,
    page: Page,
    repos: Vec<Repo>,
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
            page: Page::List,
            repos: vec![],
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
        if let Page::Browse(id, n) = page {
            self.accounts.search.update(cx, |f, cx| f.clear(w, cx));
            self.account_job(Action::Browse(id, n), cx);
        }
        cx.notify()
    }
    fn account_job(&mut self, action: Action, cx: &mut Context<Self>) {
        let panel = &mut self.accounts;
        if panel.job.is_some() {
            return;
        }
        panel.stop();
        let gen_id = panel.generation;
        let notice = match action {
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
                        panel.notice = notice;
                        if !matches!(panel.page, Page::Browse(..)) {
                            panel.page = Page::List
                        }
                    }
                    Err(e) => panel.error = Some(e),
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
        self.show(library::Panel::Clone, w, cx);
        self.lib.fields[0].update(cx, |f, cx| f.set_value(&name, w, cx));
        self.lib.fields[3].update(cx, |f, cx| f.set_value(&url, w, cx));
        self.lib.selected_account = Some((id, url, self.accounts.login(id)));
        w.focus(&self.lib.fields[1].focus_handle(cx), cx);
    }

    pub(crate) fn account_dialog(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let a = &self.accounts;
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
                Page::List => {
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
                    body=body.child(note("GitHub HTTPS only. A remote choice overrides the repository preference. Select a linked row again to unlink.".into()));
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
                            for remote in &snap.metadata.remotes {
                                if let Ok(r) = std::str::from_utf8(&remote.name) {
                                    body = body.child(binding(
                                        format!("Remote · {}", crate::repository::display(r)),
                                        Some(r.to_owned()),
                                        e.remote_accounts.get(r).copied(),
                                    ))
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
                Page::Browse(id, n) => {
                    title = format!("{}  ·  Repositories", a.login(id));
                    let q = a.search.read(cx).value().to_ascii_lowercase();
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
                            .when(a.repos.len() == 30 && n < u16::MAX, |e| {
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
                        let visibility = if r.private { "Private" } else { "Public" };
                        rows = rows.child(
                            button(
                                t,
                                ("repo", i),
                                Variant::Ghost,
                                if cfg!(unix) {
                                    State::Enabled
                                } else {
                                    State::Disabled
                                },
                                cx.listener(move |s, _, w, cx| s.pick_repo(id, i, w, cx)),
                            )
                            .child(Icon::Repository.draw(t.subtle))
                            .child(div().flex_1().truncate().child(r.full_name.clone()))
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
                el.child(div().text_color(t.error).child(e.message()))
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
