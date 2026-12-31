use super::*;
pub(super) fn control(
    t: Theme,
    label: &'static str,
    cx: &Context<Shell>,
    f: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Stateful<Div> {
    action(t, label, cx.listener(move |s, _, w, cx| f(s, w, cx)))
        .px(SM)
        .typeface(Type::Meta)
        .child(label)
}
pub(super) fn note(t: Theme, text: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(text.into())
}
fn chain(t: Theme, s: &Stack) -> Div {
    column()
        .gap(SM)
        .child(format!(
            "{}   ·   base {}",
            display(&s.name),
            short(&s.base)
        ))
        .children(s.nodes.iter().enumerate().map(|(i, n)| {
            column()
                .child(format!(
                    "{}    ←    {}",
                    short(&n.reference),
                    short(s.parent(i).unwrap_or_default())
                ))
                .child(note(
                    t,
                    format!("Starts after {}    ·    tip {:.12}", n.boundary, n.tip),
                ))
        }))
}
impl Shell {
    pub fn stack_view(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = &self.stacks;
        let form = |label, f| control(t, label, cx, move |s, w, cx| s.stack_form(f, w, cx));
        let mut panel = dialog(t, "Branch stacks")
            .track_focus(&p.focus)
            .w(relative(0.91))
            .max_w(DIALOG + QUICK)
            .max_h(relative(0.91))
            .gap(SM)
            .child(
                row()
                    .gap(SM)
                    .flex_none()
                    .child(
                        div()
                            .typeface(Type::Heading)
                            .child(if p.form == Form::Hosted {
                                "Stacked pull requests"
                            } else if p.quick {
                                "Quick stack"
                            } else {
                                "Branch stacks"
                            }),
                    )
                    .child(spacer())
                    .when(p.job.is_some(), |e| {
                        e.child(spinner(t.accent, "stack-job", cx.reduce_motion()))
                    })
                    .when(!p.writing, |e| {
                        e.when(
                            p.form != Form::Browse || p.preview.is_some() || p.proposal.is_some(),
                            |e| e.child(form("Back", Form::Browse)),
                        )
                        .child(control(t, "Refresh", cx, |s, w, cx| {
                            s.stack_reload(None, None, w, cx)
                        }))
                        .child(control(t, "Close", cx, |s, w, cx| s.dismiss(w, cx)))
                    }),
            );
        if let Some(msg) = p.notice {
            panel = panel.child(note(t, msg).text_color(t.warning))
        }
        let Some(g) = p.data.as_ref() else {
            return panel;
        };
        if p.job.is_some() {
            return panel.child(note(
                t,
                if p.writing {
                    "Verifying and saving…"
                } else {
                    "Preparing review…"
                },
            ));
        }
        if p.form == Form::Hosted {
            return panel.child(scroll("hosted-plan").child(self.hosted_view(t, cx)));
        }
        let confirm = |label: &'static str| {
            button(
                t,
                label,
                Variant::Primary,
                State::Enabled,
                cx.listener(|s, _, w, cx| s.stack_confirm(w, cx)),
            )
            .child(label)
        };
        let mut body = column().gap(SM);
        if let Some(change) = &p.proposal {
            body=body.child("Review local dependencies").child(note(t,"Only stack metadata changes. Removing a dependency leaves every Git branch and commit intact."));
            for s in change.stacks() {
                if !g.stacks().contains(s) {
                    body = body.child(chain(t, s))
                }
            }
            if change.stacks().len() < g.stacks().len()
                && let Some(s) = p.active()
            {
                body = body.child(format!("Forget {}", display(&s.name)))
            }
            body = body.child(
                row()
                    .child(confirm("Save dependencies"))
                    .child(note(t, "  ⇧ Enter")),
            )
        } else if let Some(plan) = &p.preview {
            let r = plan.record();
            body=body.child("Private replay").child(note(t,"Local history only. Affected published commits may need coordination before a future push.").text_color(t.warning));
            if let Some(s) = r.after.iter().find(|s| s.id == plan.stack()) {
                let order = std::iter::once(short(&s.base))
                    .chain(s.nodes.iter().map(|n| short(&n.reference)))
                    .collect::<Vec<_>>()
                    .join("   →   ");
                if let Some(old) = r.before.iter().find(|s| s.id == plan.stack()) {
                    let original = std::iter::once(short(&old.base))
                        .chain(old.nodes.iter().map(|n| short(&n.reference)))
                        .collect::<Vec<_>>()
                        .join("   →   ");
                    if original != order {
                        body = body.child(note(t, format!("Before    {original}")))
                    }
                }
                body = body.child(order).child(note(
                    t,
                    "Remote hints come from local refs and may be stale. No push will run.",
                ))
            }
            for (x, hint) in r.changes.iter().zip(plan.sharing()) {
                body = body
                    .child(
                        row()
                            .gap(SM)
                            .child(short(&x.reference))
                            .child(note(t, hint.clone())),
                    )
                    .child(note(t, format!("{}  →  {}", x.old, x.new)))
            }
            if let Some(stop) = plan.pause() {
                if let Some(path) = &stop.path {
                    let mut panes = row().h(ROW * 4.).flex_none();
                    for (i, label) in [(1, "New parent"), (0, "Original"), (2, "Incoming")] {
                        let lines = stop.sources[i].clone();
                        panes = panes.child(
                            column()
                                .bg(t.secondary)
                                .min_w_0()
                                .flex_1()
                                .h_full()
                                .child(note(t, label).text_color(t.accent))
                                .child(
                                    uniform_list(
                                        ("stack-source", i),
                                        lines.len(),
                                        move |range, _, _| {
                                            range
                                                .map(|j| {
                                                    note(t, display(&lines[j]))
                                                        .h(ROW)
                                                        .overflow_hidden()
                                                })
                                                .collect::<Vec<_>>()
                                        },
                                    )
                                    .flex_1(),
                                ),
                        )
                    }
                    body = body.child(display(path)).child(panes).child(
                        row()
                            .child(control(t, "New parent", cx, |s, w, cx| {
                                s.stack_choice(Choice::Current, w, cx)
                            }))
                            .child(control(t, "Incoming", cx, |s, w, cx| {
                                s.stack_choice(Choice::Incoming, w, cx)
                            }))
                            .child(control(t, "Both", cx, |s, w, cx| {
                                s.stack_choice(Choice::Both, w, cx)
                            })),
                    )
                }
                body = body
                    .child(note(
                        t,
                        "Remove conflict markers. Save a plaintext checkpoint before leaving to keep edits.",
                    ))
                    .child(p.editor.clone())
                    .child(row().child(confirm("Continue preview")))
            } else {
                body = body
                    .child(format!(
                        "{} commit mapping{}",
                        plan.mapping().len(),
                        if plan.mapping().len() == 1 { "" } else { "s" }
                    ))
                    .children(
                        plan.mapping()
                            .iter()
                            .map(|(a, b)| note(t, format!("{a}  →  {b}"))),
                    );
                if r.changes.is_empty() {
                    body = body
                        .child("No branch updates.")
                        .when(r.before != r.after, |e| {
                            e.child(row().child(confirm("Save dependencies")))
                        })
                } else if r.changes.iter().any(|x| {
                    g.catalog()
                        .get(&x.reference)
                        .is_none_or(|e| e.current || e.occupied)
                }) {
                    body = body.child(
                        note(
                            t,
                            "Switch away from all affected branches in every checkout first.",
                        )
                        .text_color(t.warning),
                    )
                } else {
                    body=body.child(note(t,"Protect original tips with local recovery refs, then update the listed branches together.")).child(row().child(confirm("Rewrite local branches")))
                }
            }
            body = body.child(row().child(control(t, "Save checkpoint", cx, |s, w, cx| {
                s.stack_save(w, cx)
            })))
        } else if p.form == Form::History {
            body = body.child("Recovery   ·   create a separate branch from an original tip");
            let total = g.history().len() + usize::from(g.pending().is_some());
            if total > 1 {
                body = body.child(
                    row()
                        .gap(SM)
                        .when(p.receipt > 0, |e| {
                            e.child(control(t, "Newer", cx, |s, _, cx| {
                                s.stacks.receipt -= 1;
                                cx.notify()
                            }))
                        })
                        .child(format!("{} / {total}", p.receipt + 1))
                        .when(p.receipt + 1 < total, |e| {
                            e.child(control(t, "Older", cx, |s, _, cx| {
                                s.stacks.receipt += 1;
                                cx.notify()
                            }))
                        }),
                )
            }
            for (j, r) in g
                .pending()
                .into_iter()
                .chain(g.history().iter().rev())
                .enumerate()
                .skip(p.receipt)
                .take(1)
            {
                let id = r.id;
                body = body.child(format!(
                    "Operation {id}   ·   {}",
                    if r.published {
                        "Updated"
                    } else if g.pending() == Some(r) {
                        "Pending"
                    } else {
                        "Original tips retained"
                    }
                ));
                if r.published && g.pending().is_none() && g.checkpoint().is_none() {
                    body = body.child(row().child(form("Archive receipt…", Form::Archive(id))))
                }
                for (i, x) in r.changes.iter().enumerate() {
                    body = body.child(
                        action(
                            t,
                            ("restore", j * 32 + i),
                            cx.listener(move |s, _, w, cx| {
                                s.stack_form(Form::Restore(id, i), w, cx)
                            }),
                        )
                        .child(format!(
                            "{}    {}    Recover…",
                            short(&x.reference),
                            x.old
                        )),
                    )
                }
            }
        } else if p.form != Form::Browse {
            let (title, action) = match p.form {
                Form::Archive(_) => (
                    "Export the completed record and remove it from this list? Recovery refs stay in Git. Restoring an archived tip requires manual Git inspection.",
                    "Archive receipt",
                ),
                Form::New => ("Stack name and local base branch", "Review"),
                Form::Adopt => ("Append an existing local branch", "Review"),
                Form::Insert => ("Insert a local branch before the selected branch", "Review"),
                Form::Move => (
                    "Destination stack name. Move the leaf only, retaining its original boundary.",
                    "Review",
                ),
                Form::Split => (
                    "New stack name. Detach the selected suffix under the same base.",
                    "Review",
                ),
                Form::Rename => ("Stack name", "Review"),
                Form::Base => ("Replay onto local base branch", "Preview"),
                Form::Restore(..) => (
                    "New recovery branch name. Existing branches stay untouched.",
                    "Create recovery branch",
                ),
                _ => (
                    "Delete the saved plan and its private edits? Git stays unchanged.",
                    "Delete checkpoint",
                ),
            };
            body = body
                .child(title)
                .when(!matches!(p.form, Form::Abandon | Form::Archive(_)), |e| {
                    e.child(p.name.clone())
                })
                .when(p.form == Form::New, |e| e.child(p.base.clone()))
                .child(row().child(control(t, action, cx, |s, w, cx| s.stack_submit(w, cx))))
        } else {
            let free = g.pending().is_none() && g.checkpoint().is_none();
            if let Some(r) = g.pending() {
                body = body.child("Interrupted update   ·   inspect before reconciling");
                for x in &r.changes {
                    body = body
                        .child(short(&x.reference))
                        .child(note(t, format!("{} → {}", x.old, x.new)))
                        .child(note(
                            t,
                            format!(
                                "Observed   {}",
                                g.catalog().get(&x.reference).map_or("Missing", |e| &e.tip)
                            ),
                        ))
                }
                let g = g.clone();
                body = body.child(row().child(control(t, "Reconcile", cx, move |s, w, cx| {
                    let g = g.clone();
                    s.stack_job(
                        true,
                        move |c| {
                            Ok(Done::Saved(if g.reconcile(&c)? {
                                "Updated tips verified."
                            } else {
                                "Original tips verified."
                            }))
                        },
                        w,
                        cx,
                    )
                })))
            } else if let Some(d) = g.checkpoint() {
                let d = d.clone();
                let g = g.clone();
                body = body.child(
                    row()
                        .child(format!("Saved preview   ·   stack {}", d.stack()))
                        .child(control(t, "Resume", cx, move |s, w, cx| {
                            let g = g.clone();
                            let d = d.clone();
                            s.stack_job(
                                false,
                                move |c| Ok(Done::Preview(Arc::new(g.preview(&d, &c)?))),
                                w,
                                cx,
                            )
                        }))
                        .child(form("Discard…", Form::Abandon)),
                )
            }
            let len = g.stacks().len();
            body = body.child(
                row()
                    .gap(SM)
                    .when(len > 1, |e| {
                        e.child(control(t, "Previous", cx, |s, w, cx| {
                            s.stack_key("left", false, w, cx);
                        }))
                        .child(format!("{} / {len}", p.index + 1))
                        .child(control(t, "Next", cx, |s, w, cx| {
                            s.stack_key("right", false, w, cx);
                        }))
                    })
                    .child(spacer())
                    .when(p.node().is_some(), |e| {
                        e.child(form("GitHub stack", Form::Hosted))
                    })
                    .when(free, |e| e.child(form("New stack", Form::New)))
                    .when(!g.history().is_empty() || g.pending().is_some(), |e| {
                        e.child(form("Recovery", Form::History))
                    }),
            );
            if let Some(stack) = p.active() {
                body = body.child(
                    row()
                        .gap(SM)
                        .child(div().typeface(Type::Heading).child(display(&stack.name)))
                        .child(badge(t, format!("Base   {}", short(&stack.base))))
                        .child(spacer())
                        .when(free && !p.quick, |e| {
                            e.child(form("Rename", Form::Rename)).child(control(
                                t,
                                "Forget…",
                                cx,
                                |s, w, cx| s.stack_edit(Edit::Forget, w, cx),
                            ))
                        }),
                );
                const PAGE: usize = 5;
                let start = p.selected / PAGE * PAGE;
                let count = stack.nodes.len();
                if count > PAGE {
                    body = body.child(
                        row()
                            .gap(SM)
                            .child(note(
                                t,
                                format!(
                                    "Branches {}–{} of {count}",
                                    start + 1,
                                    (start + PAGE).min(count)
                                ),
                            ))
                            .child(spacer())
                            .when(start > 0, |e| {
                                e.child(control(t, "Previous rows", cx, move |s, w, cx| {
                                    s.stacks.selected = start - PAGE;
                                    w.focus(&s.stacks.focus, cx);
                                    cx.notify()
                                }))
                            })
                            .when(start + PAGE < count, |e| {
                                e.child(control(t, "Next rows", cx, move |s, w, cx| {
                                    s.stacks.selected = start + PAGE;
                                    w.focus(&s.stacks.focus, cx);
                                    cx.notify()
                                }))
                            }),
                    )
                }
                for (i, n) in stack.nodes.iter().enumerate().skip(start).take(PAGE) {
                    body = body.child(
                        item(
                            t,
                            ("stack-node", i),
                            i == p.selected,
                            cx.listener(move |s, _, w, cx| {
                                s.stacks.selected = i;
                                w.focus(&s.stacks.focus, cx);
                                cx.notify()
                            }),
                        )
                        .gap(SM)
                        .child(note(t, format!("{:02}", i + 1)))
                        .child(Icon::Branch.draw(t.accent))
                        .child(short(&n.reference))
                        .child(note(
                            t,
                            format!("←  {}", short(stack.parent(i).unwrap_or_default())),
                        ))
                        .child(spacer())
                        .when_some(p.health.get(i), |e, h| {
                            e.when(h.occupied, |e| e.child(badge(t, "Worktree")))
                                .when(h.published, |e| e.child(badge(t, "Remote hint")))
                                .when_some(h.count, |e, n| {
                                    e.child(note(
                                        t,
                                        format!("{n} commit{}", if n == 1 { "" } else { "s" }),
                                    ))
                                })
                                .child(badge(t, h.state))
                        }),
                    )
                }
                if stack.nodes.is_empty() {
                    body = body.child(note(
                        t,
                        "Append a local branch to declare its dependency on the base.",
                    ))
                } else if p.health.is_empty() {
                    body = body.child("Health unavailable")
                }
                if let Some(n) = p.node() {
                    let i = p.selected;
                    let branch = n.reference.clone();
                    if let Some(link) = p.links.issues.get(&branch)
                        && self
                            .lib
                            .data
                            .active
                            .and_then(|id| self.lib.data.entries.get(&id))
                            .is_some_and(|entry| {
                                entry
                                    .hosted
                                    .values()
                                    .any(|v| *v == (link.account, link.repository))
                            })
                    {
                        body = body.child(note(
                            t,
                            format!("Linked issue #{}   ·   local association", link.number),
                        ))
                    }
                    body = body.child(note(t, format!("Original boundary   {}", n.boundary)));
                    if let Some(entry) = g.catalog().get(&branch) {
                        let tip = entry.tip.clone();
                        let at = tip.clone();
                        body = body
                            .child(note(t, format!("Current tip               {tip}")))
                            .child(
                                row()
                                    .flex_wrap()
                                    .child(control(t, "Compare parent", cx, |s, w, cx| {
                                        s.stack_compare(false, w, cx)
                                    }))
                                    .child(control(t, "Compare base", cx, |s, w, cx| {
                                        s.stack_compare(true, w, cx)
                                    }))
                                    .child(control(t, "History", cx, move |s, w, cx| {
                                        s.dismiss(w, cx);
                                        s.run_history(tip.clone(), w, cx)
                                    }))
                                    .child(control(t, "Worktrees", cx, move |s, w, cx| {
                                        s.worktrees(
                                            false,
                                            Some(crate::worktrees::Origin::Branch(branch.clone())),
                                            w,
                                            cx,
                                        )
                                    }))
                                    .child(control(t, "Branch at tip", cx, move |s, w, cx| {
                                        s.branch_at(
                                            crate::branches::Action::Create,
                                            at.clone(),
                                            w,
                                            cx,
                                        )
                                    })),
                            )
                    }
                    if free && !p.quick {
                        body = body.child(
                            row()
                                .flex_wrap()
                                .child(control(t, "Restack all", cx, |s, w, cx| {
                                    s.stack_preview(Order::From(0), w, cx)
                                }))
                                .when(i > 0, |e| {
                                    e.child(control(t, "Restack from here", cx, move |s, w, cx| {
                                        s.stack_preview(Order::From(i), w, cx)
                                    }))
                                    .child(control(
                                        t,
                                        "Earlier",
                                        cx,
                                        move |s, w, cx| s.stack_preview(Order::Earlier(i), w, cx),
                                    ))
                                })
                                .when(i + 1 < stack.nodes.len(), |e| {
                                    e.child(control(t, "Later", cx, move |s, w, cx| {
                                        s.stack_preview(Order::Later(i), w, cx)
                                    }))
                                })
                                .when(i > 0, |e| e.child(form("Split here", Form::Split)))
                                .when(
                                    i > 0
                                        && p.health
                                            .get(i)
                                            .and_then(|h| h.count)
                                            .is_some_and(|c| c >= 2),
                                    |e| {
                                        e.child(control(
                                            t,
                                            "Move first commit to parent",
                                            cx,
                                            move |s, w, cx| {
                                                s.stack_preview(Order::Promote(i), w, cx)
                                            },
                                        ))
                                    },
                                )
                                .when(i + 1 == stack.nodes.len() && len > 1, |e| {
                                    e.child(form("Move leaf", Form::Move))
                                })
                                .child(form("Change base", Form::Base))
                                .child(form("Insert", Form::Insert))
                                .child(control(t, "Remove…", cx, move |s, w, cx| {
                                    s.stack_edit(Edit::Remove(i), w, cx)
                                })),
                        )
                    }
                }
                if free {
                    body = body.child(row().child(form("Append branch", Form::Adopt)))
                }
            } else {
                body = body.child("No local stacks").child(note(
                    t,
                    "Create a stack, then append local branches in dependency order.",
                ))
            }
            body=body.child(note(t,"← →  stacks       ↑ ↓  branches       Enter  compare       N  new       A  append       R  preview       H  GitHub"))
        }
        panel.child(scroll("stack-body").child(body))
    }
}
