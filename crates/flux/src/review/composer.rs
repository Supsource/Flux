use super::Action::Mutate;
use super::view::control;
use super::*;
use flux_git::mutation::{CommitInfo, Failure, Person, Undo};

pub(super) struct Draft {
    pub subject: Entity<Input>,
    pub body: Entity<Input>,
    pub name: Entity<Input>,
    pub email: Entity<Input>,
    pub info: Option<CommitInfo>,
    identity_error: Option<Failure>,
    pub amend: Option<flux_git::Head>,
    pub configuring: bool,
    pub undo: Option<Undo>,
    pub revision: u64,
}
impl Draft {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let mut new = |kind, label| {
            let v = cx.new(|cx| Input::new(kind, label, cx));
            cx.subscribe(&v, |s, e, _: &Edited, cx| {
                if let Some(d) = &mut s.review.tab.draft
                    && (d.subject == e || d.body == e || d.name == e || d.email == e)
                {
                    d.revision += 1;
                    if (d.subject == e || d.body == e)
                        && let Some(dir) = s.review.tab.git_dir.clone()
                    {
                        let (subject, body) = d.message(cx);
                        s.save_message(&dir, &subject, &body, cx);
                    }
                    s.review.cancel_preview();
                }
                cx.notify()
            })
            .detach();
            v
        };
        Self {
            subject: new(Field::Single, "Commit subject"),
            body: new(Field::Multi, "Description (optional)"),
            name: new(Field::Single, "Repository name for commits"),
            email: new(Field::Single, "Repository email"),
            info: None,
            identity_error: None,
            amend: None,
            configuring: false,
            undo: None,
            revision: 0,
        }
    }
    pub fn message(&self, cx: &App) -> (String, String) {
        (
            self.subject.read(cx).value().into(),
            self.body.read(cx).value().into(),
        )
    }
    pub fn person(&self, cx: &App) -> Person {
        Person {
            name: self.name.read(cx).value().trim().into(),
            email: self.email.read(cx).value().trim().into(),
        }
    }
}
impl Shell {
    pub(super) fn load_identity(&mut self, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let Some(d) = &mut self.review.tab.draft else {
            return;
        };
        d.info = None;
        d.identity_error = None;
        let generation = snap.generation;
        let location = snap.location.clone();
        let cancel = Cancel::default();
        if let Some(old) = self.review.identity_job.replace(cancel.clone()) {
            old.cancel()
        }
        let check = cancel.clone();
        let task = cx.background_spawn(async move { CommitInfo::read(&snap, &cancel) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            if check.check().is_err() {
                return;
            }
            let _ = weak.update(cx, |s, cx| {
                if s.repo
                    .current
                    .as_ref()
                    .is_some_and(|(_, v)| v.generation == generation && v.location == location)
                    && let Some(d) = &mut s.review.tab.draft
                {
                    match result {
                        Ok(info) => d.info = Some(info),
                        Err(e) => d.identity_error = Some(e),
                    }
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub(super) fn compose(&mut self, op: Write, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, snap)) = &self.repo.current else {
            return;
        };
        self.review.cancel_preview();
        let tab = &mut self.review.tab;
        tab.composing = true;
        tab.browsing = false;
        let d = tab.draft.get_or_insert_with(|| {
            let d = Draft::new(cx);
            if !self.lib.data.no_drafts
                && let Some((subject, body)) = self
                    .lib
                    .drafts
                    .as_ref()
                    .and_then(|d| d.get(&snap.location.git_dir))
            {
                d.subject.update(cx, |v, _| v.initialize(subject));
                d.body.update(cx, |v, _| v.initialize(body));
            }
            d
        });
        if op == Write::CloseComposer {
            tab.composing = false;
            if let Some(c) = self.review.identity_job.take() {
                c.cancel()
            }
            w.focus(&self.review.focus, cx);
            return;
        }
        if op == Write::ClearDraft {
            d.subject.update(cx, |v, cx| v.clear(w, cx));
            d.body.update(cx, |v, cx| v.clear(w, cx));
            d.amend = None;
        }
        if op == Write::Identity {
            d.configuring = !d.configuring
        }
        if op == Write::Amend {
            if d.amend.is_some() {
                d.amend = None
            } else if let Some(i) = &d.info
                && i.can_amend()
            {
                d.amend = Some(snap.metadata.head.clone());
                if d.subject.read(cx).value().is_empty()
                    && d.body.read(cx).value().is_empty()
                    && let Some(msg) = &i.previous_message
                {
                    let (summary, body) = msg.split_once('\n').unwrap_or((msg, ""));
                    d.subject.update(cx, |v, cx| v.set_value(summary, w, cx));
                    d.body.update(cx, |v, cx| {
                        v.set_value(body.strip_prefix('\n').unwrap_or(body), w, cx)
                    });
                }
            }
        }
        let target = if d.configuring { &d.name } else { &d.subject };
        w.focus(&target.focus_handle(cx), cx);
        if op == Write::Compose || d.info.is_none() {
            self.load_identity(cx)
        }
    }
    pub(super) fn composer(&self, t: Theme, cx: &Context<Self>) -> Div {
        let tab = &self.review.tab;
        let (Some(d), Some((_, snap))) = (&tab.draft, &self.repo.current) else {
            return div();
        };
        let amend = d.amend.is_some();
        let count = snap.status.as_ref().map_or(0, |s| s.summary.staged);
        let head = &snap.metadata.head;
        let branch = head
            .branch()
            .map(|b| display(&String::from_utf8_lossy(&b.0)))
            .unwrap_or_else(|| "Detached HEAD".into());
        let chars = d.subject.read(cx).value().chars().count();
        let mut fields = column()
            .gap(SM)
            .p(LG)
            .max_w(px(720.))
            .child(
                row()
                    .child(Icon::Commit.draw(t.accent))
                    .child(div().typeface(Type::Heading).child(if amend {
                        "Amend commit"
                    } else {
                        "New commit"
                    }))
                    .child(spacer())
                    .child(control(
                        t,
                        "Back to diff",
                        Mutate(Write::CloseComposer),
                        false,
                        cx,
                    )),
            )
            .child(div().text_color(t.subtle).child(format!(
                "{branch}   ·   {count} staged   ·   Only the index is recorded"
            )))
            .child(
                row().child("Subject").child(spacer()).child(
                    div()
                        .typeface(Type::Meta)
                        .text_color(if chars > 72 { t.warning } else { t.muted })
                        .child(format!("{chars} / 72 suggested")),
                ),
            )
            .child(d.subject.clone())
            .child(d.body.clone())
            .child(row().child(if self.lib.drafts.is_some() {
                control(
                    t,
                    if self.lib.data.no_drafts {
                        "Save drafts locally · Off"
                    } else {
                        "Save drafts locally · On"
                    },
                    Mutate(Write::Remember),
                    !self.lib.data.no_drafts,
                    cx,
                )
                .tooltip(tooltip(
                    t,
                    "All repositories. Clear draft removes a saved message.",
                ))
                .into_any_element()
            } else {
                div()
                    .text_color(t.subtle)
                    .child("Session-only draft")
                    .into_any_element()
            }));
        let Some(i) = &d.info else {
            let fields = if let Some(error) = d.identity_error {
                fields
                    .child(div().text_color(t.warning).child(error.message()))
                    .child(
                        row()
                            .child(control(
                                t,
                                "Recheck identity",
                                Mutate(Write::Compose),
                                false,
                                cx,
                            ))
                            .child(control(
                                t,
                                "Clear draft",
                                Mutate(Write::ClearDraft),
                                false,
                                cx,
                            )),
                    )
            } else {
                fields.child("Checking identity and policy…")
            };
            return div()
                .flex_1()
                .min_w_0()
                .child(scroll("commit-form").child(fields));
        };
        let who = i.author_for(amend);
        let mut issue = i.policy;
        if !who.valid() || !i.committer.valid() {
            issue = Some(Failure::Identity)
        }
        if d.amend.as_ref().is_some_and(|old| old != head) {
            issue = Some(Failure::Stale)
        }
        fields = fields
            .child(
                row()
                    .flex_wrap()
                    .child(div().truncate().text_color(t.subtle).child(format!(
                        "Author   {} <{}>",
                        display(&who.name),
                        display(&who.email)
                    )))
                    .child(spacer())
                    .child(control(
                        t,
                        "Identity",
                        Mutate(Write::Identity),
                        d.configuring,
                        cx,
                    )),
            )
            .when(who != &i.committer, |e| {
                e.child(div().text_color(t.subtle).child(format!(
                    "Committer   {} <{}>",
                    display(&i.committer.name),
                    display(&i.committer.email)
                )))
            });
        if d.configuring {
            fields = fields
                .child(divider(t))
                .child("Local user.name and user.email · shared by this repository’s worktrees")
                .child(d.name.clone())
                .child(d.email.clone())
                .child(row().child(control(
                    t,
                    "Save repository identity",
                    Mutate(Write::SaveIdentity),
                    true,
                    cx,
                )));
        }
        if amend && let Some(h) = d.amend.as_ref().and_then(|h| h.commit()) {
            fields = fields.child(div().text_color(t.warning).child(format!(
                "Replacing {:.10} · {}. The commit ID will change. {}",
                h.id.0,
                display(&String::from_utf8_lossy(&h.summary)),
                if i.shared {
                    "Known remote-tracking history contains this commit."
                } else {
                    "Remote state has not been verified."
                }
            )))
        }
        if let Some(e) = issue {
            fields = fields.child(div().text_color(t.warning).child(e.message()))
        }
        let ready = issue.is_none()
            && (amend || count > 0)
            && !d.subject.read(cx).value().trim().is_empty()
            && !self.review.writing();
        fields = fields.child(divider(t)).child(
            row()
                .flex_wrap()
                .when(i.can_amend() || amend, |e| {
                    e.child(control(
                        t,
                        if amend { "Exit amend" } else { "Amend HEAD" },
                        Mutate(Write::Amend),
                        amend,
                        cx,
                    ))
                })
                .child(control(
                    t,
                    "Clear draft",
                    Mutate(Write::ClearDraft),
                    false,
                    cx,
                ))
                .when(
                    d.undo.as_ref().is_some_and(|u| u.matches(snap)) && !i.shared,
                    |e| e.child(control(t, "Undo commit", Mutate(Write::Undo), false, cx)),
                )
                .child(spacer())
                .child(
                    button(
                        t,
                        "submit-commit",
                        Variant::Primary,
                        if ready {
                            State::Enabled
                        } else {
                            State::Disabled
                        },
                        cx.listener(|s, _, w, cx| s.review_action(Mutate(Write::Submit), w, cx)),
                    )
                    .child(if amend {
                        "Review amendment"
                    } else {
                        "Review commit"
                    }),
                ),
        );
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .child(scroll("commit-form").child(fields))
    }
}
