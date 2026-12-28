use super::*;
impl Shell {
    pub fn sync_button(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        if let Some(job) = self.lib.data.active.and_then(|id| self.sync.jobs.get(&id)) {
            if matches!(job.stage, Stage::Updating | Stage::Integrating) {
                return row()
                    .gap(XS)
                    .id("publishing")
                    .child(spinner(t.accent, "progress", cx.reduce_motion()))
                    .child(format!("{:?}", job.stage));
            }
            let text = if job.cancel.check().is_err() {
                "Stopping…".into()
            } else {
                format!("{:?} · Cancel", job.stage)
            };
            return action(
                t,
                "cancel-transfer",
                cx.listener(|s, _, w, cx| s.remote_action(Action::Cancel, w, cx)),
            )
            .child(spinner(t.accent, "remote-progress", cx.reduce_motion()))
            .child(text);
        }
        let state = self.active_remote();
        let caption = state.map_or_else(
            || "Remotes".to_owned(),
            |s| {
                if s.remotes.is_empty() {
                    "Add remote".into()
                } else {
                    s.divergence.label()
                }
            },
        );
        action(
            t,
            "remotes",
            cx.listener(|s, _, w, cx| {
                s.remote_action(
                    if s.active_remote().is_some_and(|s| s.remotes.is_empty()) {
                        Action::Add
                    } else {
                        Action::Manage
                    },
                    w,
                    cx,
                )
            }),
        )
        .aria_label("Manage remotes and review local divergence")
        .child(Icon::Fetch.draw(t.accent))
        .child(caption)
    }

    pub fn remote_dialog(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut panel = dialog(t, "Synchronization")
            .track_focus(&self.sync.focus)
            .gap(SM)
            .max_h(relative(0.9));
        let Some(r) = &self.sync.review else {
            return panel;
        };
        let state = &r.state;
        let page = r.action;
        let meta = |text: String| div().typeface(Type::Meta).text_color(t.subtle).child(text);
        let mut body = column().gap(SM);
        let mut enabled =
            self.lib.data.active == Some(r.id) && !self.sync.running(r.id) && !state.restricted;
        let field = |n: usize, title: &'static str| {
            column()
                .gap(XS)
                .child(meta(title.into()))
                .child(self.sync.fields[n].clone())
        };
        let go = |a: Action| {
            button(
                t,
                a.label(),
                Variant::Secondary,
                if self.remote_available(a) {
                    State::Enabled
                } else {
                    State::Disabled
                },
                cx.listener(move |s, _, w, cx| s.remote_page(a, w, cx)),
            )
            .child(a.label())
        };
        let selector = |label: &'static str, selected: bool, change: fn(&mut Review)| {
            action(
                t,
                label,
                cx.listener(move |s, _, _, cx| {
                    if let Some(r) = &mut s.sync.review {
                        change(r);
                        cx.notify()
                    }
                }),
            )
            .child(if selected { "✓" } else { "○" })
            .child(label)
        };
        panel = panel
            .child(
                row()
                    .gap(SM)
                    .child(Icon::Fetch.draw(t.accent))
                    .child(div().typeface(Type::Heading).child(page.label()))
                    .child(spacer())
                    .child(
                        action(t, "close-sync", cx.listener(|s, _, w, cx| s.dismiss(w, cx)))
                            .child("Close"),
                    ),
            )
            .child(divider(t));
        if let Some(p) = &self.sync.uncertain
            && matches!(page, Action::Manage | Action::Verify)
        {
            body = body.child(meta(format!(
                "Pending {} · verify {} / {} · intended {}",
                p.operation,
                crate::repository::display(&p.remote),
                crate::repository::display(&p.branch),
                p.intended
            )))
        }
        let target = self.sync.fields[0].read(cx).value().to_owned();
        if matches!(
            page,
            Action::Push
                | Action::Publish
                | Action::Track
                | Action::Verify
                | Action::Lease
                | Action::Rename
                | Action::Add
        ) {
            enabled &= !target.trim().is_empty()
        }
        if matches!(page, Action::Add | Action::Urls) {
            enabled &= !self.sync.fields[1].read(cx).value().trim().is_empty()
        }

        let upstream = state
            .upstream
            .as_ref()
            .map(|(n, b)| format!("{n}/{b}"))
            .unwrap_or_else(|| "No upstream".into());
        body = body.child(
            row()
                .gap(SM)
                .child(Icon::Branch.draw(t.accent))
                .child(div().flex_1().truncate().child(format!(
                    "{}  →  {upstream}",
                    state.branch.as_deref().unwrap_or("Detached")
                )))
                .child(badge(t, state.divergence.label())),
        );
        if let Divergence::Counts { ahead, behind } = state.divergence
            && ahead > 0
            && behind > 0
        {
            body = body.child(meta(
                "Both sides have unique commits. Resolve divergence outside Flux before pulling."
                    .into(),
            ))
        }
        if state.incomplete {
            body = body.child(div().text_color(t.warning).child(Issue::History.message()));
            enabled &= !page.network()
        }
        if state.restricted {
            body = body.child(
                div()
                    .text_color(t.warning)
                    .child(Issue::UnsafeConfig.message()),
            )
        }
        if !matches!(page, Action::Add | Action::All) {
            let mut list = row().flex_wrap().gap(XS);
            for (i, remote) in state.remotes.iter().enumerate() {
                let name = remote.name.clone();
                list = list.child(
                    button(
                        t,
                        ("choose-remote", i),
                        if r.name == name {
                            Variant::Primary
                        } else {
                            Variant::Ghost
                        },
                        State::Enabled,
                        cx.listener(move |s, _, w, cx| {
                            if let Some(r) = s.sync.review.as_mut() {
                                r.name = name.clone();
                            }
                            s.remote_page(page, w, cx)
                        }),
                    )
                    .child(remote.name.clone()),
                )
            }
            body = body.child(list)
        }
        if let Ok(remote) = state.remote(&r.name)
            && !matches!(page, Action::Add | Action::All)
        {
            if !remote.supported {
                enabled = false;
                body = body.child(
                    div()
                        .text_color(t.warning)
                        .child(Issue::UnsafeConfig.message()),
                )
            }
            for (i, url) in remote.fetch.iter().chain(&remote.push).enumerate() {
                let value = url.clone();
                body = body.child(
                    row()
                        .gap(SM)
                        .child(meta(if remote.push.is_empty() {
                            if page.push_url() {
                                "Push".into()
                            } else if page == Action::Manage {
                                "Fetch & push".into()
                            } else {
                                "Fetch".into()
                            }
                        } else if i < remote.fetch.len() {
                            "Fetch".into()
                        } else {
                            "Push".into()
                        }))
                        .child(div().flex_1().truncate().child(url.clone()))
                        .child(
                            action(t, ("copy-url", i), move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(value.clone()))
                            })
                            .child("Copy"),
                        ),
                )
            }
            if page == Action::Manage {
                if let Some(name) = &state.push_default {
                    body = body.child(meta(format!(
                        "Git push default · {name} · select destination explicitly"
                    )))
                }
                let last = self
                    .sync
                    .last
                    .get(&(r.id, r.name.clone()))
                    .map(|v| format!("Fetched {} min ago", v.elapsed().as_secs() / 60))
                    .unwrap_or_else(|| "No fetch recorded this session".into());
                body = body
                    .child(meta(format!("Local counts  ·  {last}")))
                    .child(meta(remote.refspecs.join(", ")))
                    .child(divider(t))
                    .child(
                        row().flex_wrap().gap(XS).children(
                            [Action::Fetch, Action::Pull, Action::Push, Action::Publish]
                                .into_iter()
                                .map(go),
                        ),
                    )
                    .child(
                        row().flex_wrap().gap(XS).children(
                            [Action::Track, Action::Verify, Action::All]
                                .into_iter()
                                .map(go),
                        ),
                    )
                    .child(header(t, "Remote settings"))
                    .child(
                        row().flex_wrap().gap(XS).children(
                            [Action::Add, Action::Urls, Action::Rename, Action::Remove]
                                .into_iter()
                                .map(go),
                        ),
                    )
                    .child(
                        row()
                            .flex_wrap()
                            .child(
                                action(
                                    t,
                                    "remote-accounts",
                                    cx.listener(|s, _, w, cx| s.open_accounts(w, cx)),
                                )
                                .child("Account links…"),
                            )
                            .child(go(Action::Lease)),
                    );
            }
        } else if page == Action::Manage {
            body = body.child("No remotes configured.").child(go(Action::Add))
        }
        if page == Action::Manage {
            body = body.child(
                action(
                    t,
                    "remote-refresh",
                    cx.listener(|s, _, w, cx| s.remote_action(Action::Refresh, w, cx)),
                )
                .child("Refresh local state"),
            );
        }
        if matches!(page, Action::Add | Action::Rename) {
            body = body.child(field(0, "Remote name"))
        }
        if matches!(page, Action::Add | Action::Urls) {
            body = body.child(field(
                1,
                "Fetch URL or trusted absolute bare path · omit credentials",
            ))
        }
        if page == Action::Urls {
            body = body.child(field(2, "Separate push URL · blank uses fetch URL"))
        }
        if matches!(page, Action::Rename | Action::Remove) {
            body=body.child(meta("Only local configuration changes. Existing tracking refs and upstream names remain. Reconfigure tracking separately.".into()))
        }
        if matches!(
            page,
            Action::Push | Action::Publish | Action::Track | Action::Verify | Action::Lease
        ) {
            body = body.child(field(0, "Destination branch"))
        }
        if page == Action::Fetch {
            body = body
                .child(selector("Prune missing tracking refs", r.prune, |r| {
                    r.prune = !r.prune
                }))
                .child(selector("Include new tags", r.tags, |r| r.tags = !r.tags))
        }
        if page == Action::All {
            body = body.child(meta(
                "Fetch sequentially without account credentials. Stops on the first failure."
                    .into(),
            ));
            for remote in &state.remotes {
                body = body.child(div().truncate().child(format!(
                    "{}  ·  {}",
                    remote.name,
                    remote.fetch.join(", ")
                )))
            }
        }
        if page == Action::Pull {
            enabled &= state
                .upstream
                .as_ref()
                .is_some_and(|v| v.0 == r.name && v.1 == target);
            body=body.child(meta("Fetch the configured upstream, then fast-forward clean files only. Fetch results remain if integration stops.".into()))
        }
        if page == Action::Publish {
            body = body
                .child(meta(
                    "Target existence unverified. Create only if absent.".into(),
                ))
                .child(selector("Set upstream after publication", r.track, |r| {
                    r.track = !r.track
                }))
        }
        if page.network()
            && page != Action::All
            && let Ok(remote) = state.remote(&r.name)
        {
            let url = remote.destination(page.push_url()).unwrap_or_default();
            body = body.child(header(t, "Authentication"));
            if !cfg!(unix) && flux_git::credential::github_path(url).is_some() {
                body = body.child(meta(
                    "Account transport unavailable here. Use a public URL or trusted SSH.".into(),
                ))
            }
            if cfg!(unix) && flux_git::credential::github_path(url).is_some() {
                let mut choices = row().flex_wrap().gap(XS).child(selector(
                    "Anonymous",
                    r.account.is_none(),
                    |r| r.account = None,
                ));
                let entry = self.lib.data.entries.get(&r.id);
                let preferred = entry
                    .and_then(|e| e.remote_accounts.get(&r.name).copied().or(e.github))
                    .or(self.sync.accounts.primary);
                for (&id, user) in &self.sync.accounts.users {
                    choices = choices.child(
                        action(
                            t,
                            ("use-account", id),
                            cx.listener(move |s, _, _, cx| {
                                if let Some(r) = &mut s.sync.review {
                                    r.account = Some(id);
                                    cx.notify()
                                }
                            }),
                        )
                        .child(format!(
                            "{}@{}{}",
                            if r.account == Some(id) { "✓ " } else { "" },
                            user.login,
                            if preferred == Some(id) {
                                " · preferred"
                            } else {
                                ""
                            }
                        )),
                    )
                }
                body = body.child(choices).child(
                    action(
                        t,
                        "accounts",
                        cx.listener(|s, _, w, cx| s.open_accounts(w, cx)),
                    )
                    .child("Manage accounts…"),
                );
            } else {
                body = body.child(meta(
                    if url.starts_with("https://") {
                        "Anonymous HTTPS"
                    } else if std::path::Path::new(url).is_absolute() || url.starts_with("file:///")
                    {
                        "Local Git · continue only for a trusted bare repository"
                    } else {
                        "OpenSSH · strict host verification"
                    }
                    .into(),
                ))
            }
        }
        if matches!(page, Action::Push | Action::Publish | Action::Lease) {
            body = body.child(meta(format!(
                "Local tip  {}",
                state.tip.as_deref().unwrap_or("Unavailable")
            )));
            if page.push_url()
                && state
                    .remote(&r.name)
                    .and_then(|remote| remote.destination(true))
                    .is_ok_and(|url| flux_git::credential::github_path(url).is_some())
            {
                body=body.child(meta("GitHub requires Contents write access. Workflow edits may require additional approval.".into()))
            }
            if let Some(p) = &self.sync.uncertain {
                enabled = false;
                body = body.child(format!(
                    "Verify {} / {} before pushing. Intended {}",
                    p.remote, p.branch, p.intended
                ))
            }
            if page == Action::Push
                && state
                    .remote(&r.name)
                    .is_ok_and(|v| v.push.is_empty() || v.push == v.fetch)
            {
                body = body.child(meta(format!(
                    "Last known target  {}",
                    state
                        .tracking(&r.name, &target)
                        .unwrap_or("Unknown · may create a branch")
                )))
            }
            if page == Action::Lease {
                let expected = state.tracking(&r.name, &target);
                enabled &= expected.is_some()
                    && state
                        .remote(&r.name)
                        .is_ok_and(|v| v.push.is_empty() || v.push == v.fetch);
                body=body.child(meta(format!("Expected  {}",expected.unwrap_or("Fetch the target first")))).child(div().text_color(t.error).child("This can replace remote history. Confirm the exact expected commit above. A changed lease will fail."))
            }
        }
        panel = panel.child(scroll("remote-form").flex_initial().child(body));
        if page != Action::Manage {
            panel = panel.child(divider(t)).child(
                row()
                    .justify_between()
                    .child(
                        action(
                            t,
                            "back-sync",
                            cx.listener(|s, _, w, cx| s.remote_page(Action::Manage, w, cx)),
                        )
                        .child("‹ Remotes"),
                    )
                    .child(
                        button(
                            t,
                            "execute-remote",
                            if matches!(page, Action::Lease | Action::Remove) {
                                Variant::Destructive
                            } else {
                                Variant::Primary
                            },
                            if enabled {
                                State::Enabled
                            } else {
                                State::Disabled
                            },
                            cx.listener(|s, _, w, cx| s.start_remote(w, cx)),
                        )
                        .child(page.label()),
                    ),
            )
        }
        panel
    }
}
