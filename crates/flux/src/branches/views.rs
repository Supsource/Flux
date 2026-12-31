use super::*;
fn meta(t: Theme, text: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(text.into())
}
fn compact(
    t: Theme,
    label: &'static str,
    cx: &Context<Shell>,
    f: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Stateful<Div> {
    action(t, label, cx.listener(move |s, _, w, cx| f(s, w, cx)))
        .typeface(Type::Meta)
        .px(SM)
        .child(label)
}
impl Shell {
    pub fn branch_dialog(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = &self.branches;
        let title = match p.page {
            Quick => "Switch branch",
            Manage => "Branches",
            Create => "Create branch",
            Switch => "Switch branch",
            Rename => "Rename local branch",
            Delete => "Delete local branch",
            Detach => "Detach HEAD",
            Merge => "Merge preview",
            Compare => "Compare branches",
            _ => "Branches",
        };
        let go = |label, a| compact(t, label, cx, move |s, w, cx| s.branch_page(a, w, cx));
        let listing = matches!(p.page, Manage | Quick);
        let mut panel = dialog(t, title)
            .track_focus(&p.focus)
            .w(relative(0.88))
            .max_w(if p.page == Quick {
                DIALOG + SWATCH
            } else {
                DIALOG + QUICK
            })
            .max_h(relative(0.91))
            .gap(SM)
            .child(
                row()
                    .flex_none()
                    .child(div().typeface(Type::Heading).child(title))
                    .child(spacer())
                    .when(p.job.is_some() || p.writing, |el| {
                        el.child(spinner(t.accent, "branch-spin", cx.reduce_motion()))
                    })
                    .when(p.page == Quick, |el| el.child(go("Manage", Manage)))
                    .child(compact(t, "Stacks", cx, |s, w, cx| {
                        s.stacks(false, None, w, cx)
                    }))
                    .when(!listing, |el| el.child(go("‹ Branches", Manage)))
                    .child(compact(t, "Close", cx, |s, w, cx| s.dismiss(w, cx))),
            );
        if let Some(error) = p.error {
            panel = panel.child(div().text_color(t.warning).child(error))
        }
        let Some(b) = &p.catalog else {
            return panel.when(p.job.is_none(), |el| {
                el.child(compact(t, "Refresh", cx, |s, w, cx| {
                    s.branches(Manage, w, cx)
                }))
            });
        };
        if listing {
            panel = panel.h(relative(0.78)).child(p.query.clone());
            if p.page == Manage {
                panel = panel
                    .child(row().flex_none().flex_wrap().gap(XS).children(
                        FILTERS.iter().enumerate().map(|(i, (name, _))| {
                            compact(t, name, cx, move |s, _, cx| {
                                s.branches.filter = i;
                                s.branches.filter(cx);
                                cx.notify()
                            })
                            .when(i == p.filter, |el| el.bg(t.selected).text_color(t.accent))
                        }),
                    ))
                    .child(divider(t));
            }
            let weak = cx.weak_entity();
            let list = uniform_list("branches", p.rows.len(), move |range, _, cx| {
                let Some(view) = weak.upgrade() else {
                    return vec![];
                };
                let p = &view.read(cx).branches;
                let Some(b) = &p.catalog else { return vec![] };
                range
                    .filter_map(|i| {
                        let e = b.entries().get(*p.rows.get(i)?)?;
                        let v = view.clone();
                        let mut label = display(e.name());
                        if p.org.grouped {
                            label = label.replace('/', "  ›  ")
                        }
                        let kind = if e.current {
                            "Current"
                        } else if e.occupied {
                            "Worktree"
                        } else if e.default_hint {
                            "Default · local hint"
                        } else if e.remote() {
                            "Remote"
                        } else if e.local() {
                            "Local"
                        } else {
                            "Tag"
                        };
                        Some(
                            item(t, ("branch", i), i == p.selected, move |_, w, cx| {
                                v.update(cx, |s, cx| {
                                    s.branches.selected = i;
                                    if s.branches.page == Quick {
                                        s.choose_branch(w, cx)
                                    }
                                    cx.notify()
                                })
                            })
                            .w_full()
                            .gap(SM)
                            .child(Icon::Branch.draw(if e.current { t.accent } else { t.muted }))
                            .child(div().flex_1().truncate().child(format!(
                                "{}{}",
                                if p.org.favorites.contains(&e.reference) {
                                    "★  "
                                } else {
                                    ""
                                },
                                label
                            )))
                            .when(!e.upstream.is_empty(), |el| {
                                el.child(meta(t, display(&e.upstream)).max_w(MENU).truncate())
                            })
                            .child(meta(t, kind))
                            .child(
                                div()
                                    .typeface(Type::Key)
                                    .text_color(t.muted)
                                    .child(format!("{:.8}", e.tip)),
                            ),
                        )
                    })
                    .collect()
            })
            .track_scroll(&p.scroll)
            .flex_1()
            .min_h_0();
            panel = panel.child(list).child(divider(t));
            if p.page == Manage {
                panel = panel.child(
                    row()
                        .flex_none()
                        .flex_wrap()
                        .child(meta(t, format!("Local refs · {}", p.rows.len())))
                        .child(spacer())
                        .child(compact(
                            t,
                            if p.org.grouped { "Flat" } else { "Group paths" },
                            cx,
                            |s, w, cx| {
                                s.branches.org.grouped ^= true;
                                s.branches.filter(cx);
                                s.save_branches(None, w, cx)
                            },
                        ))
                        .child(compact(t, "Refresh", cx, |s, w, cx| {
                            s.branches.invalidate();
                            s.branches(Manage, w, cx)
                        }))
                        .child(compact(t, "Remotes", cx, |s, w, cx| {
                            s.remote_action(crate::sync::Action::Manage, w, cx)
                        })),
                );
            }
        }
        let Some(e) = p.entry() else {
            return panel.child(meta(
                t,
                if b.entries().is_empty() {
                    "No branch tips yet. Create a first commit in Working changes."
                } else {
                    "No matching branches."
                },
            ));
        };
        let heading = format!("{}   ·   {:.12}", display(&e.reference), e.tip);
        panel = panel.child(
            column()
                .gap(XS)
                .flex_none()
                .child(div().typeface(Type::Label).truncate().child(heading))
                .child(
                    meta(
                        t,
                        format!(
                            "{}   {}   {}",
                            display(&e.subject),
                            display(&e.author),
                            e.date
                        ),
                    )
                    .truncate(),
                ),
        );
        if p.page == Quick {
            return panel.child(meta(t, "↑ ↓  Navigate     Enter  Review     Esc  Close"));
        }
        if !listing {
            panel = panel.child(divider(t))
        }
        let mut enabled = p.job.is_none() && !p.writing && p.error.is_none();
        let mut confirm = None;
        let mut body = column().gap(SM);
        match p.page {
            Manage => {
                if let Some(link) = p.org.issues.get(&e.reference)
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
                    body=body.child(meta(t,format!("Flux local association · issue #{} · repository ID {} · original commit {:.12}",link.number,link.repository,link.original)));
                }
                let fav = if p.org.favorites.contains(&e.reference) {
                    "Unfavorite"
                } else {
                    "Favorite"
                };
                if e.local() || e.remote() {
                    let oid = e.tip.clone();
                    body = body.child(compact(
                        t,
                        "New worktree from tip…",
                        cx,
                        move |s, w, cx| {
                            s.worktrees(
                                false,
                                Some(crate::worktrees::Origin::At(oid.clone())),
                                w,
                                cx,
                            )
                        },
                    ));
                }
                if e.occupied {
                    let reference = e.reference.clone();
                    body = body.child(compact(t, "Show worktree", cx, move |s, w, cx| {
                        s.worktrees(
                            false,
                            Some(crate::worktrees::Origin::Branch(reference.clone())),
                            w,
                            cx,
                        )
                    }));
                    body = body.child(meta(
                        t,
                        "In use by another worktree. Switch, rename and delete are unavailable.",
                    ))
                }
                if !e.upstream.is_empty() {
                    let upstream = e.upstream.clone();
                    body = body.child(
                        row()
                            .when(b.get(&e.upstream).is_some(), |el| {
                                el.child(compact(t, "Compare upstream", cx, move |s, w, cx| {
                                    s.branches.base = Some(upstream.clone());
                                    s.branch_page(Compare, w, cx)
                                }))
                            })
                            .child(
                                meta(
                                    t,
                                    format!(
                                        "Tracking {}{}",
                                        display(&e.upstream),
                                        if b.get(&e.upstream).is_none() {
                                            "  ·  unavailable"
                                        } else {
                                            ""
                                        }
                                    ),
                                )
                                .truncate()
                                .flex_1(),
                            ),
                    )
                }
                body = body
                    .child(
                        row()
                            .flex_wrap()
                            .gap(XS)
                            .child(go("Create from here", Create))
                            .when(e.local() && !e.current && !e.occupied, |el| {
                                el.child(go("Switch", Switch)).child(go("Delete", Delete))
                            })
                            .when(e.local() && !e.occupied, |el| {
                                el.child(go("Rename", Rename))
                            })
                            .child(go(fav, Favorite))
                            .child(go("Copy name", Copy))
                            .child(go("Detach…", Detach)),
                    )
                    .child(
                        row()
                            .flex_wrap()
                            .gap(XS)
                            .child(compact(t, "Set base", cx, |s, _, cx| {
                                s.branches.base = s.branches.entry().map(|v| v.reference.clone());
                                cx.notify()
                            }))
                            .child(go("Compare", Compare))
                            .when(!e.current, |el| el.child(go("Preview merge", Merge)))
                            .child(
                                meta(t, format!("Base  {}", p.base.as_deref().unwrap_or("HEAD")))
                                    .truncate()
                                    .flex_1(),
                            ),
                    );
            }
            Create | Rename | Detach => {
                if p.page == Create
                    && let Some((link, title, _)) = &p.issue
                {
                    body = body
                        .child(format!("Issue #{} · {}", link.number, title))
                        .child(meta(
                            t,
                            display(&b.snapshot().location.root.to_string_lossy()),
                        ))
                        .child("Local association only. No publication or GitHub link.")
                }
                if p.page != Detach {
                    body = body
                        .child(meta(t, "Local branch name"))
                        .child(p.name.clone());
                    let n = p.name.read(cx).value();
                    if let Err(issue) = b.valid_name(n) {
                        enabled = false;
                        if !n.is_empty() {
                            body = body.child(div().text_color(t.warning).child(issue.message()))
                        }
                    }
                }
                if p.page != Rename {
                    body = body
                        .child(meta(
                            t,
                            "Override source with a full 40-character commit ID",
                        ))
                        .child(p.commit.clone());
                    let id = p.commit.read(cx).value();
                    if !id.is_empty()
                        && (id.len() != 40 || !id.bytes().all(|v| v.is_ascii_hexdigit()))
                    {
                        enabled = false;
                        body = body.child("Enter a complete hexadecimal commit ID.")
                    }
                }
                if p.page == Create {
                    for (label, record) in [
                        ("Use last deleted tip", &p.org.last_deleted),
                        ("Use previous HEAD", &p.org.previous_head),
                    ] {
                        if let Some((name, tip)) = record {
                            let id = tip.clone();
                            body = body.child(
                                row()
                                    .child(compact(t, label, cx, move |s, w, cx| {
                                        s.branches
                                            .commit
                                            .update(cx, |v, cx| v.set_value(&id, w, cx))
                                    }))
                                    .child(
                                        meta(t, format!("{}   {:.12}", display(name), tip))
                                            .truncate(),
                                    ),
                            );
                        }
                    }
                }
                if p.page == Create {
                    body = body.child(
                        row()
                            .child(compact(
                                t,
                                if p.switch {
                                    "✓ Switch after creation"
                                } else {
                                    "○ Switch after creation"
                                },
                                cx,
                                |s, _, cx| {
                                    s.branches.switch ^= true;
                                    cx.notify()
                                },
                            ))
                            .when(e.remote() && p.commit.read(cx).value().is_empty(), |el| {
                                el.child(compact(
                                    t,
                                    if p.track {
                                        "✓ Track upstream"
                                    } else {
                                        "○ Track upstream"
                                    },
                                    cx,
                                    |s, _, cx| {
                                        s.branches.track ^= true;
                                        cx.notify()
                                    },
                                ))
                            }),
                    );
                } else if p.page == Rename {
                    body = body.child("Local only. The remote branch keeps its name.")
                } else {
                    body=body.child("HEAD will point directly at a commit. Create a branch before leaving to keep new commits reachable.")
                }
                confirm = Some(title)
            }
            Switch => {
                body=body.child("Switch this worktree only. Staged, working, untracked or ignored files block checkout. Drafts stay with this worktree.");
                confirm = Some("Switch branch")
            }
            Delete => {
                body=body.child(format!("Delete {} locally only if its tip is contained in HEAD. Remote branches are unchanged. No automatic undo.",display(e.name()))).child(meta(t,e.tip.clone()));
                enabled &= p.deletion == Some(true);
                body = body.child(meta(
                    t,
                    match p.deletion {
                        Some(true) => {
                            "Reachable from the current branch. Other references are preserved."
                        }
                        Some(false) => "Unmerged commits. Safe deletion blocked.",
                        None => "Checking reachability…",
                    },
                ));
                if !e.upstream.is_empty() {
                    body = body.child(meta(
                        t,
                        format!(
                            "Tracking {} · local configuration retained",
                            display(&e.upstream)
                        ),
                    ))
                }
                confirm = Some("Delete local branch")
            }
            Merge | Compare => {
                let merging = p.page == Merge;
                if !merging {
                    body = body.child(row().child(compact(
                        t,
                        if p.relative {
                            "Use direct endpoints"
                        } else {
                            "Use merge base"
                        },
                        cx,
                        |s, w, cx| {
                            s.branches.relative ^= true;
                            s.branch_page(Compare, w, cx)
                        },
                    )))
                }
                let rel = if merging {
                    p.plan.as_ref().map(|v| v.relationship())
                } else {
                    p.comparison.as_ref().map(|v| &v.relationship)
                };
                if let Some(r) = rel {
                    let base = if merging {
                        b.head().map(|e| e.reference.as_str()).unwrap_or("HEAD")
                    } else {
                        p.base.as_deref().unwrap_or("HEAD")
                    };
                    body = body
                        .child(div().typeface(Type::Label).child(format!(
                            "{}  ·  {} only here   {} incoming",
                            r.label(),
                            r.only_left,
                            r.only_right
                        )))
                        .child(meta(t, format!("Target  {}   {}", display(base), r.left)))
                        .child(meta(t, format!("Source  {}", r.right)))
                        .child(meta(t, format!("Merge bases  {}", r.bases.join("  "))));
                }
                if let Some(plan) = &p.plan {
                    body = body.child(go("Review comparison", Compare));
                    match plan.strategy() {
                        Strategy::Current => {
                            body = body.child("Already integrated. No changes required.")
                        }
                        Strategy::Conflicts => {
                            confirm = Some("Start manual merge");
                            body = body.child(
                                div()
                                    .text_color(t.warning)
                                    .child("Conflicts predicted. One ordinary file only. Protect HEAD and start without committing."),
                            )
                        }
                        Strategy::FastForward => confirm = Some("Fast-forward"),
                        Strategy::ThreeWay => {
                            if let Some(v) = plan.identity() {
                                body = body.child(meta(
                                    t,
                                    format!(
                                        "Commit as {} <{}>",
                                        display(&v.author.name),
                                        display(&v.author.email)
                                    ),
                                ))
                            }
                            body = body.child(p.message.clone());
                            confirm = Some("Create merge commit");
                            enabled &= !p.message.read(cx).value().trim().is_empty()
                        }
                    }
                    body = body
                        .child(meta(
                            t,
                            format!("{} affected · showing up to 30", plan.paths().len()),
                        ))
                        .children(plan.paths().iter().take(30).map(|v| meta(t, display(v))));
                }
                if let Some(v) = &p.comparison {
                    body = body.child(
                        row()
                            .child(badge(
                                t,
                                if v.relative {
                                    "Merge base → source"
                                } else {
                                    "Direct endpoints"
                                },
                            ))
                            .child(meta(t, format!("{} files", v.files.len())))
                            .when(!v.files.is_empty(), |el| {
                                el.child(compact(t, "View diff", cx, |s, w, cx| {
                                    if let Some(v) = s.branches.comparison.clone() {
                                        s.dismiss(w, cx);
                                        s.show_delta(v.delta.clone(), 0, cx)
                                    }
                                }))
                            }),
                    );
                    let offset = v.offset;
                    let next = offset + v.commits.len();
                    body = body.child(
                        row()
                            .child(meta(
                                t,
                                format!(
                                    "{} unique commits",
                                    v.relationship.only_left + v.relationship.only_right
                                ),
                            ))
                            .when(offset > 0, |el| {
                                el.child(compact(t, "Previous", cx, move |s, _, cx| {
                                    s.commit_page(offset.saturating_sub(40), cx)
                                }))
                            })
                            .when(
                                (next as u64)
                                    < v.relationship.only_left + v.relationship.only_right,
                                |el| {
                                    el.child(compact(t, "Next", cx, move |s, _, cx| {
                                        s.commit_page(next, cx)
                                    }))
                                },
                            ),
                    );
                    body = body.children(v.commits.iter().map(|m| {
                        meta(
                            t,
                            format!(
                                "{}  {:.8}   {}   ·   {}  {}",
                                if m.right { "Source" } else { "Target" },
                                m.id,
                                display(&m.subject),
                                display(&m.author),
                                m.time
                            ),
                        )
                        .truncate()
                    }));
                }
            }
            _ => (),
        }
        if matches!(p.page, Switch | Detach | Create)
            && matches!(b.snapshot().metadata.head, flux_git::Head::Detached(_))
        {
            body = body.child(
                div()
                    .text_color(t.warning)
                    .child("Detached commits may become unreachable. Create a branch here first."),
            )
        }
        panel = panel.child(
            div()
                .id("branch-details")
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        );
        if matches!(p.page, Switch | Detach)
            && let Some(st) = &b.snapshot().status
            && !st.summary.clean()
        {
            enabled = false;
            let x = st.summary;
            panel = panel.child(meta(
                t,
                format!(
                    "Review changes first · {} staged, {} unstaged, {} untracked, {} conflicts",
                    x.staged, x.unstaged, x.untracked, x.conflicts
                ),
            ))
        }
        if let Some(label) = confirm {
            panel = panel.child(
                row()
                    .flex_none()
                    .child(spacer())
                    .child(go("Cancel", Manage))
                    .child(
                        button(
                            t,
                            "confirm-branch",
                            if p.page == Delete {
                                Variant::Destructive
                            } else {
                                Variant::Primary
                            },
                            if enabled {
                                State::Enabled
                            } else {
                                State::Disabled
                            },
                            cx.listener(|s, _, w, cx| s.confirm_branch(w, cx)),
                        )
                        .aria_label(label)
                        .child(label),
                    ),
            );
        }
        panel
    }
}
