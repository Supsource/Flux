use super::views::{control, note};
use super::*;

#[derive(Default)]
pub(super) struct Board {
    pub report: Option<Arc<Report>>,
    pub confirm: Option<Arc<Review>>,
    pub editing: bool,
    draft: bool,
}
impl Shell {
    fn hosted_target(&self, remote: &str) -> Option<Target> {
        let entry = self.lib.data.entries.get(&self.lib.data.active?)?;
        let &(account, repository) = entry.hosted.get(remote)?;
        Some(Target {
            account,
            repository,
            remote: remote.to_owned(),
            stack: self.stacks.active()?.id,
        })
    }
    fn hosted_inspect(&mut self, remote: &str, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(target), Some(store), Some(g)) = (
            self.hosted_target(remote),
            self.lib.store.clone(),
            self.stacks.data.clone(),
        ) else {
            return;
        };
        self.stack_job(
            false,
            move |c| {
                Ok(match target.inspect(&store, &g, &c) {
                    Ok(r) => Done::Hosted(Arc::new(r)),
                    Err(e) => Done::Provider(e),
                })
            },
            w,
            cx,
        )
    }
    fn hosted_confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let (Some(report), Some(v), Some(g), Some(store)) = (
            &p.hosted.report,
            p.hosted.confirm.clone(),
            p.data.clone(),
            self.lib.store.clone(),
        ) else {
            return;
        };
        let k = report.scope();
        let Some(target) = self.hosted_target(&k.remote) else {
            return;
        };
        if target.account != k.account
            || target.repository != k.repository
            || target.stack != k.stack
        {
            return;
        }
        self.stack_job(
            true,
            move |c| {
                Ok(match target.confirm(&store, &g, &v, &c) {
                    Ok(()) => Done::Changed(
                        "Stack step verified. Reopen GitHub stack for the next review.",
                    ),
                    Err(e) => Done::Provider(e),
                })
            },
            w,
            cx,
        )
    }
    fn compose_stack(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.stacks;
        let Some(report) = &p.hosted.report else {
            return;
        };
        let Some(row) = report.rows().get(p.selected) else {
            return;
        };
        let saved = report.composition(row);
        let title = saved.map_or(row.head.as_str(), |v| v.title.as_str());
        p.name.update(cx, |v, cx| v.set_value(title, w, cx));
        p.editor = cx.new(|cx| Input::new(Field::Multi, "Pull request description", cx));
        p.editor.update(cx, |v, cx| {
            v.set_value(saved.map_or("", |v| &v.body), w, cx)
        });
        p.hosted.draft = saved.is_none_or(|v| v.draft);
        p.hosted.editing = true;
        w.focus(&p.name.focus_handle(cx), cx);
        cx.notify()
    }
    fn save_stack_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let (Some(report), Some(store)) = (p.hosted.report.clone(), self.lib.store.clone()) else {
            return;
        };
        let (index, title, body, draft) = (
            p.selected,
            p.name.read(cx).value().to_owned(),
            p.editor.read(cx).value().to_owned(),
            p.hosted.draft,
        );
        self.stack_job(
            true,
            move |_| {
                Ok(
                    match report.save_composition(&store, index, title, body, draft) {
                        Ok(r) => Done::Hosted(Arc::new(r)),
                        Err(e) => Done::Provider(e),
                    },
                )
            },
            w,
            cx,
        )
    }
    pub(super) fn hosted_review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.stacks;
        let Some(report) = &p.hosted.report else {
            return;
        };
        let Some(row) = report.rows().get(p.selected) else {
            return;
        };
        let Some(step) = row.action else { return };
        if step == Step::Create && !p.hosted.editing {
            return self.compose_stack(w, cx);
        }
        let (title, body) = if step == Step::Create {
            (
                p.name.read(cx).value().to_owned(),
                p.editor.read(cx).value().to_owned(),
            )
        } else {
            Default::default()
        };
        match report.review(p.selected, title, body, p.hosted.draft) {
            Ok(v) => {
                p.hosted.confirm = Some(Arc::new(v));
                p.notice = None;
                w.focus(&p.focus, cx)
            }
            Err(e) => p.notice = Some(e.message()),
        }
        cx.notify()
    }
    pub(super) fn hosted_view(&self, t: Theme, cx: &Context<Self>) -> Div {
        let p = &self.stacks;
        let Some(stack) = p.active() else {
            return column();
        };
        let mut b = column().gap(SM).child(
            row()
                .gap(SM)
                .child(display(&stack.name))
                .child(badge(t, format!("{} branches", stack.nodes.len()))),
        );
        let Some(report) = &p.hosted.report else {
            b = b.child(note(
                t,
                "Local plan   ·   same-repository branches   ·   no network requests yet",
            ));
            for (i, n) in stack.nodes.iter().enumerate() {
                b = b.child(
                    row()
                        .gap(SM)
                        .child(Icon::Branch.draw(t.accent))
                        .child(short(&n.reference))
                        .child(note(
                            t,
                            format!("→   {}", short(stack.parent(i).unwrap_or_default())),
                        ))
                        .child(spacer())
                        .child(badge(t, "Not checked")),
                )
            }
            if let Some(e) = self
                .lib
                .data
                .active
                .and_then(|id| self.lib.data.entries.get(&id))
                && !e.hosted.is_empty()
            {
                b=b.child(note(t,"Choose a verified destination to inspect GitHub. Only the selected account is used."));
                for (i, (remote, (account, repo))) in e.hosted.iter().enumerate() {
                    let name = remote.clone();
                    b = b.child(
                        action(
                            t,
                            ("inspect-stack", i),
                            cx.listener(move |s, _, w, cx| s.hosted_inspect(&name, w, cx)),
                        )
                        .child(format!(
                            "Inspect {}   ·   account {account}   ·   repository {repo}",
                            display(remote)
                        )),
                    )
                }
            } else {
                b=b.child(note(t,"Verify a GitHub remote in Accounts to inspect publication and pull requests. Local stacks remain available.")).child(row().child(control(t,"GitHub accounts",cx,|s,w,cx|s.open_accounts(w,cx))))
            }
            return b;
        };
        let k = report.scope();
        if report.simulated() {
            b = b.child(
                note(
                    t,
                    "Development fixture   ·   simulated GitHub responses   ·   writes disabled",
                )
                .text_color(t.warning),
            )
        }
        b = b.child(note(
            t,
            format!(
                "{}   ·   {}   ·   account {}   ·   repository {}",
                display(&k.name),
                display(&k.remote),
                k.account,
                k.repository
            ),
        ));
        let Some(r) = report.rows().get(p.selected) else {
            return b;
        };
        if let Some(v) = &p.hosted.confirm {
            b = b
                .child(div().typeface(Type::Heading).child(v.step().label()))
                .child(format!("{}   →   {}", r.head, r.base))
                .child(note(t, format!("Local tip   {}", r.tip)))
                .child(note(
                    t,
                    format!("Remote head   {}", r.remote.as_deref().unwrap_or("Absent")),
                ))
                .child(note(
                    t,
                    format!("Target tip   {}", r.target.as_deref().unwrap_or("Absent")),
                ));
            if let Some(pr) = &r.pull {
                b = b.child(note(
                    t,
                    format!(
                        "PR #{}   ·   original base {}   ·   {}",
                        pr.number,
                        display(&pr.target),
                        pr.base
                    ),
                ))
            }
            if v.step() == Step::Create {
                b = b
                    .child(if v.draft() {
                        "Draft"
                    } else {
                        "Ready for review"
                    })
                    .child(display(v.title()))
                    .child(note(t, display(v.body())))
            }
            b=b.child(note(t,match v.step(){
 Step::Lease=>"This replaces shared history at the exact remote head above. Coordinate with collaborators.",
 Step::Retarget=>"Only the base changes. Diffs, comments, check requirements and approvals may change.",
 Step::Adopt|Step::Link=>"Save a local association only. No Git or GitHub changes.",
 Step::Create=>"Create one pull request. GitHub may notify reviewers and trigger workflows.",
 Step::Reconcile=>"Accept the matching observation. No remote mutation will be repeated.",
 _=>"Publish only this committed branch. Remote workflows may run."
 }).text_color(t.warning));
            return b.child(
                row()
                    .gap(SM)
                    .child(control(t, "Cancel review", cx, |s, w, cx| {
                        s.stacks.hosted.confirm = None;
                        w.focus(&s.stacks.focus, cx);
                        cx.notify()
                    }))
                    .child(
                        button(
                            t,
                            "hosted-confirm",
                            Variant::Primary,
                            if report.simulated() {
                                State::Disabled
                            } else {
                                State::Enabled
                            },
                            cx.listener(|s, _, w, cx| s.hosted_confirm(w, cx)),
                        )
                        .child("Confirm this step"),
                    ),
            );
        }
        if p.hosted.editing {
            b = b
                .child(format!("{}   →   {}", r.head, r.base))
                .child(note(
                    t,
                    "Title and Markdown description   ·   saved drafts are local plaintext",
                ))
                .child(p.name.clone())
                .child(p.editor.clone());
            if report.composition(r).is_some_and(|v| !v.matches(r)) {
                return b.child(note(t,"Saved for a different revision. Copy the draft for review. Submission blocked.").text_color(t.warning));
            }
            return b.child(
                row()
                    .flex_wrap()
                    .child(control(
                        t,
                        if p.hosted.draft {
                            "Draft ✓"
                        } else {
                            "Ready for review"
                        },
                        cx,
                        |s, _, cx| {
                            s.stacks.hosted.draft = !s.stacks.hosted.draft;
                            cx.notify()
                        },
                    ))
                    .when(!report.simulated(), |e| {
                        e.child(control(t, "Save draft", cx, |s, w, cx| {
                            s.save_stack_text(w, cx)
                        }))
                    })
                    .when(r.action == Some(Step::Create), |e| {
                        e.child(control(t, "Review creation", cx, |s, w, cx| {
                            s.hosted_review(w, cx)
                        }))
                    }),
            );
        }
        if let Some((name, last)) = report.latest() {
            b = b.child(note(
                t,
                format!(
                    "Last verified   ·   {}   ·   {}",
                    last.label(),
                    display(name)
                ),
            ))
        }
        if let Some((node, step)) = report.pending() {
            b = b.child(
                note(
                    t,
                    format!(
                        "Uncertain   ·   {}   ·   member {node}. Inspect before continuing.",
                        step.label()
                    ),
                )
                .text_color(t.warning),
            )
        }
        b = b.child(note(
            t,
            format!(
                "{} verified steps   ·   one confirmation per change   ·   ↑ ↓ select",
                report.completed()
            ),
        ));
        for (i, row) in report
            .rows()
            .iter()
            .enumerate()
            .skip(p.selected / 5 * 5)
            .take(5)
        {
            b = b.child(
                item(
                    t,
                    ("hosted-row", i),
                    i == p.selected,
                    cx.listener(move |s, _, w, cx| {
                        s.stacks.selected = i;
                        w.focus(&s.stacks.focus, cx);
                        cx.notify()
                    }),
                )
                .gap(SM)
                .child(row.head.clone())
                .child(note(t, format!("→ {}", row.base)))
                .child(spacer())
                .when_some(row.pull.as_ref(), |e, pr| {
                    e.child(note(t, format!("#{} {}", pr.number, row.state)))
                })
                .child(badge(t, row.health)),
            )
        }
        b = b
            .child(note(t, format!("Local tip        {}", r.tip)))
            .child(note(
                t,
                format!("Remote tip    {}", r.remote.as_deref().unwrap_or("Absent")),
            ));
        if let Some(pr) = &r.pull {
            let project = k.project();
            let rev = pr.clone();
            b = b.child(
                row()
                    .gap(SM)
                    .child(note(
                        t,
                        format!("PR #{}   →   {}", pr.number, display(&pr.target)),
                    ))
                    .when(!report.simulated(), |e| {
                        e.child(control(
                            t,
                            "Files, reviews and checks",
                            cx,
                            move |s, w, cx| s.stack_pull(project.clone(), rev.clone(), w, cx),
                        ))
                    }),
            );
        }
        if let Some(h) = p.health.get(p.selected)
            && let Some(n) = h.count
        {
            b = b.child(note(
                t,
                format!(
                    "{n} unique local commit{}   ·   {}",
                    if n == 1 { "" } else { "s" },
                    h.state
                ),
            ))
        }
        if let Some(node) = p.node()
            && let Some(link) = p.links.issues.get(&node.reference)
            && link.account == k.account
            && link.repository == k.repository
        {
            b = b.child(note(
                t,
                format!("Local issue association   #{}", link.number),
            ))
        }
        if r.state == "Merged" {
            b=b.child(note(t,"Fetch and verify the new base. Remove only the merged dependency locally, then preview the remaining stack using the saved boundaries.").text_color(t.warning))
        }
        b.child(
            row()
                .flex_wrap()
                .when_some(r.action, |e, step| {
                    e.child(control(t, step.label(), cx, |s, w, cx| {
                        s.hosted_review(w, cx)
                    }))
                })
                .when(r.pull.is_none() && r.action != Some(Step::Create), |e| {
                    e.child(control(t, "Compose", cx, |s, w, cx| s.compose_stack(w, cx)))
                })
                .when(!report.simulated(), |e| {
                    let name = k.remote.clone();
                    e.child(control(t, "Recheck GitHub", cx, move |s, w, cx| {
                        s.hosted_inspect(&name, w, cx)
                    }))
                })
                .child(control(t, "Compare parent", cx, |s, w, cx| {
                    s.stack_compare(false, w, cx)
                })),
        )
    }
}
