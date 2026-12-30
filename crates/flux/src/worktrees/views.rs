use super::*;
fn control(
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
fn note(t: Theme, text: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(text.into())
}
fn path(v: &Path) -> String {
    display(&v.to_string_lossy())
}
fn branch(m: &Member) -> String {
    display(
        m.branch
            .as_deref()
            .and_then(|s| s.strip_prefix("refs/heads/"))
            .unwrap_or(if m.bare {
                "Bare repository"
            } else {
                "Detached HEAD"
            }),
    )
}
fn summary(i: &Inspection) -> String {
    let s = i.summary;
    format!(
        "{} staged    {} unstaged    {} untracked    {} ignored    {} conflicts    ·    {}",
        s.staged,
        s.unstaged,
        s.untracked,
        s.ignored,
        s.conflicts,
        i.operation
            .map_or("No operation".into(), |o| format!("{o:?}"))
    )
}
impl Shell {
    pub fn tree_dialog(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = &self.trees;
        let title = if p.review.is_some() {
            "Review worktree operation"
        } else if p.form == Form::Repair {
            "Repair moved worktree"
        } else if p.form == Form::Move {
            "Move worktree"
        } else if p.form == Form::Lock {
            "Lock worktree"
        } else if p.form != Form::Browse {
            "Create worktree"
        } else if p.quick {
            "Switch worktree"
        } else {
            "Worktrees"
        };
        let refresh = |label| control(t, label, cx, |s, w, cx| s.worktrees(false, None, w, cx));
        let mut panel = dialog(t, title)
            .track_focus(&p.focus)
            .w(relative(0.91))
            .max_w(if p.quick {
                DIALOG + SWATCH
            } else {
                DIALOG + QUICK
            })
            .max_h(relative(0.91))
            .gap(SM)
            .child(
                row()
                    .flex_none()
                    .gap(SM)
                    .child(div().typeface(Type::Heading).child(title))
                    .when_some(p.family.as_ref(), |e, g| {
                        e.child(badge(t, g.entries().len().to_string()))
                    })
                    .child(spacer())
                    .when(p.job.is_some(), |e| {
                        e.child(spinner(t.accent, "trees-job", cx.reduce_motion()))
                    })
                    .when(!p.writing, |e| {
                        e.child(refresh(if p.quick {
                            "Manage"
                        } else if p.form != Form::Browse || p.review.is_some() {
                            "Back"
                        } else {
                            "Refresh"
                        }))
                        .child(control(t, "Close", cx, |s, w, cx| s.dismiss(w, cx)))
                    }),
            );
        if let Some(msg) = p.message {
            panel = panel.child(note(t, msg).text_color(t.warning))
        }
        if p.writing {
            return panel.child("Applying reviewed operation…");
        }
        let Some(g) = &p.family else { return panel };
        if let Some(record) = &p.pending {
            let listed = |p: &Path| {
                if g.entries().iter().any(|m| m.root == p) {
                    "listed"
                } else {
                    "absent from list"
                }
            };
            let title = format!(
                "Interrupted {}   ·   {}   {}",
                display(&record.action),
                display(record.branch.as_deref().unwrap_or("Detached")),
                display(&record.head)
            );
            let paths = format!(
                "{} ({}) → {} ({})",
                path(&record.source),
                listed(&record.source),
                path(&record.destination),
                listed(&record.destination)
            );
            let help = "Check Git and both paths. Acknowledgement only clears this record.";
            panel = panel
                .child(note(t, title).text_color(t.warning))
                .child(note(t, paths))
                .child(row().child(note(t, help).flex_1()).child(control(
                    t,
                    "I inspected the result",
                    cx,
                    |s, w, cx| s.tree_confirm(w, cx),
                )));
        }
        if let Some(r) = &p.review {
            let (action, reference, sha) = describe(r);
            let removing = r.action() == &Intent::Remove;
            let variant = if removing {
                Variant::Destructive
            } else {
                Variant::Primary
            };
            let warning = "Deletes the checkout directory and its metadata. Branch remains. No saved commit draft. No automatic undo.";
            let confirm = button(
                t,
                "apply-tree",
                variant,
                State::Enabled,
                cx.listener(|s, _, w, cx| s.tree_confirm(w, cx)),
            )
            .child(format!("Confirm · {action}"));
            let link = r.inspection().location.git_dir.join("gitdir");
            return panel
                .child(divider(t))
                .child(div().typeface(Type::Label).child(action))
                .child(path(&r.target().root))
                .when(r.destination() != r.target().root, |e| {
                    e.child(format!("→  {}", path(r.destination())))
                })
                .child(display(reference.as_deref().unwrap_or("Detached HEAD")))
                .child(note(t, sha))
                .child(note(t, summary(r.inspection())))
                .when(matches!(r.action(), Intent::Repair(_)), |e| {
                    e.child(note(t, format!("Update {}", path(&link))))
                })
                .when_some(
                    if let Intent::Lock(v) = r.action() {
                        Some(v)
                    } else {
                        None
                    },
                    |e, v| e.child(display(v)),
                )
                .when(removing, |e| {
                    e.child(div().text_color(t.warning).child(warning))
                })
                .child(row().child(spacer()).child(confirm));
        }
        let form = |label, a| {
            control(t, label, cx, move |s, w, cx| s.tree_form(a, w, cx))
                .when(p.form == a, |e| e.bg(t.selected).text_color(t.accent))
        };
        if p.form != Form::Browse {
            let creating = !matches!(p.form, Form::Lock | Form::Move | Form::Repair);
            if creating {
                panel =
                    panel.child(note(t, format!("Family   ·   {}", path(&g.id().0))).truncate());
                panel = panel.child(match &p.origin {
                    Some(Origin::At(id)) => note(t, format!("From local commit   ·   {id}")),
                    Some(Origin::Issue(i, _)) => note(
                        t,
                        format!(
                            "Issue #{}   ·   Local association   ·   {}",
                            i.number, i.original
                        ),
                    ),
                    Some(Origin::Pull(n, id)) => note(
                        t,
                        format!("Pull request #{n}   ·   Detached local snapshot   ·   {id}"),
                    ),
                    _ => row()
                        .gap(SM)
                        .child(form("New branch", Form::New))
                        .child(form("Existing branch", Form::Existing))
                        .child(form("Detach at HEAD", Form::Detached)),
                });
            }
            if !matches!(p.form, Form::Detached | Form::Move | Form::Repair) {
                panel = panel
                    .child(note(
                        t,
                        match p.form {
                            Form::Lock => "Optional lock reason",
                            Form::Existing => "Local branch to check out",
                            _ => "New local branch",
                        },
                    ))
                    .child(p.name.clone())
            }
            if p.form != Form::Lock {
                panel = panel
                    .child(note(
                        t,
                        if p.form == Form::Repair {
                            "Exact location of the externally moved checkout"
                        } else {
                            "Destination   ·   New directory outside any checkout"
                        },
                    ))
                    .child(p.path.clone())
            }
            return panel.child(
                row()
                    .when(creating, |e| {
                        e.child(control(
                            t,
                            if self.lib.data.open_created_worktree {
                                "✓ Open after creation"
                            } else {
                                "Open after creation: off"
                            },
                            cx,
                            |s, _, cx| {
                                s.lib.data.open_created_worktree =
                                    !s.lib.data.open_created_worktree;
                                s.persist(cx)
                            },
                        ))
                    })
                    .child(spacer())
                    .child(
                        control(t, "Review…", cx, |s, w, cx| s.tree_prepare(None, w, cx))
                            .bg(t.selected)
                            .text_color(t.accent),
                    ),
            );
        }
        let weak = cx.weak_entity();
        let list = uniform_list("worktree-list", p.rows.len(), move |range, _, cx| {
            let Some(view) = weak.upgrade() else {
                return vec![];
            };
            let p = &view.read(cx).trees;
            let Some(g) = &p.family else { return vec![] };
            range
                .filter_map(|i| {
                    let m = g.entries().get(*p.rows.get(i)?)?;
                    let v = view.clone();
                    let tag = if m.prunable.is_some() {
                        "Missing / stale"
                    } else if m.lock.is_some() {
                        "Locked"
                    } else if m.main {
                        "Main"
                    } else {
                        "Linked"
                    };
                    Some(
                        item(t, ("member", i), i == p.selected, move |_, w, cx| {
                            v.update(cx, |s, cx| {
                                s.trees.selected = i;
                                s.check_tree(
                                    if s.trees.quick {
                                        Use::Open
                                    } else {
                                        Use::Status
                                    },
                                    w,
                                    cx,
                                )
                            })
                        })
                        .w_full()
                        .gap(SM)
                        .child(Icon::Branch.draw(if m.root == g.active() {
                            t.accent
                        } else {
                            t.muted
                        }))
                        .child(div().flex_1().truncate().child(branch(m)))
                        .child(note(t, path(&m.root)).flex_1().truncate())
                        .when(m.root == g.active(), |e| e.child(badge(t, "Active")))
                        .when_some(p.overview.get(&p.rows[i]), |e, label| {
                            e.child(note(t, label.clone()))
                        })
                        .child(note(t, tag))
                        .child(
                            note(t, format!("{:.8}", m.head.as_deref().unwrap_or("—")))
                                .typeface(Type::Key),
                        ),
                    )
                })
                .collect()
        })
        .track_scroll(&p.scroll)
        .flex_1()
        .min_h_0();
        let can_write = p.pending.is_none() && self.lib.store.is_some();
        panel = panel
            .h(if p.quick {
                relative(0.56)
            } else {
                relative(0.80)
            })
            .when(!p.quick, |e| {
                e.child(
                    row()
                        .flex_none()
                        .child(
                            note(t, format!("Shared Git directory   ·   {}", path(&g.id().0)))
                                .flex_1()
                                .truncate(),
                        )
                        .child(control(t, "Scan status", cx, |s, w, cx| {
                            s.scan_trees(w, cx)
                        }))
                        .when(can_write, |e| {
                            e.child(form("+ New worktree", Form::New).text_color(t.accent))
                        }),
                )
            })
            .child(p.query.clone())
            .child(divider(t))
            .child(list);
        let Some(m) = p.current() else {
            return panel.child("No matching worktrees");
        };
        if p.quick {
            return panel.child(note(
                t,
                "↑ ↓   Navigate      ↵   Open worktree      Esc   Close",
            ));
        }
        let mut details = column()
            .gap(SM)
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .typeface(Type::Label)
                            .child(branch(m)),
                    )
                    .child(note(t, m.head.clone().unwrap_or_default()).typeface(Type::Key)),
            )
            .child(note(t, path(&m.root)));
        if let Some(lock) = &m.lock {
            details = details.child(note(t, format!("Locked   ·   {}", display(lock))))
        }
        if let Some(reason) = &m.prunable {
            details = details.child(
                note(
                    t,
                    format!("Verify storage before repair. {}", display(reason)),
                )
                .text_color(t.warning),
            )
        }
        let check = |label, a| control(t, label, cx, move |s, w, cx| s.check_tree(a, w, cx));
        let mut tools = row()
            .flex_wrap()
            .gap(XS)
            .child(check("Inspect", Use::Status));
        if m.prunable.is_some() && can_write && !m.main && m.lock.is_none() {
            tools = tools.child(form("Repair…", Form::Repair))
        }
        if let Some(v) = m.root.to_str() {
            let text = v.to_owned();
            tools = tools.child(control(t, "Copy path", cx, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            }))
        }
        if m.branch.is_some() {
            let text = m
                .branch
                .as_deref()
                .unwrap_or_default()
                .trim_start_matches("refs/heads/")
                .to_owned();
            tools = tools.child(control(t, "Copy branch", cx, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            }))
        }
        if let Some(i) = &p.inspection {
            let registration = self
                .lib
                .data
                .entries
                .iter()
                .find(|(_, e)| e.identity == i.location.git_dir && e.root == i.location.root);
            if let Some((&id, e)) = registration {
                tools = tools
                    .child(control(
                        t,
                        if e.favorite { "Unfavorite" } else { "Favorite" },
                        cx,
                        move |s, _, cx| s.favorite(id, cx),
                    ))
                    .child(control(t, "Rename…", cx, move |s, w, cx| {
                        s.show(crate::library::Panel::Edit(id), w, cx)
                    }));
            }
            details = details.child(note(t, summary(i)));
            tools = tools
                .when(m.root != g.active(), |e| {
                    e.child(check("Open", Use::Open).bg(t.selected).text_color(t.accent))
                })
                .when(registration.is_none(), |e| {
                    e.child(check("Register", Use::Register))
                })
                .child(check("Folder", Use::Folder));
            #[cfg(target_os = "macos")]
            {
                tools = tools
                    .child(check("Zed", Use::Editor))
                    .child(check("Terminal", Use::Terminal))
            }
            if m.root != g.active()
                && let Some(reference) = m.branch.clone()
                && let Some(expected) = m.head.clone()
            {
                tools = tools.child(control(t, "Compare", cx, move |s, w, cx| {
                    s.compare_worktree(reference.clone(), expected.clone(), w, cx)
                }))
            }
            if can_write && !m.main {
                if m.lock.is_some() {
                    tools = tools.child(control(t, "Unlock…", cx, |s, w, cx| {
                        s.tree_prepare(Some(Intent::Unlock), w, cx)
                    }))
                } else {
                    tools = tools.child(form("Lock…", Form::Lock));
                    if m.root != g.active() && m.branch.is_some() {
                        tools = tools.child(form("Move…", Form::Move)).child(
                            control(t, "Remove…", cx, |s, w, cx| {
                                s.tree_prepare(Some(Intent::Remove), w, cx)
                            })
                            .text_color(t.error),
                        )
                    }
                }
            }
        }
        panel.child(divider(t)).child(
            scroll("tree-details")
                .max_h(ROW * 5.)
                .child(details.child(tools)),
        )
    }
}
