use super::*;
use crate::branches::Action as BranchAction;

pub(super) fn control(
    t: Theme,
    label: &'static str,
    cx: &Context<Shell>,
    f: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Stateful<Div> {
    action(
        t,
        label,
        cx.listener(move |s, _, w, cx| {
            f(s, w, cx);
            cx.notify()
        }),
    )
    .px(SM)
    .typeface(Type::Meta)
    .child(label)
}
fn identity(s: &str) -> String {
    display(s.rsplit_once('>').map(|(n, _)| &s[..=n.len()]).unwrap_or(s))
}
pub(super) fn meta(t: Theme, s: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .child(s.into())
}
fn graph_cell(t: Theme, r: Arc<Row>, width: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let Some(n) = &r.graph else { return };
            let at = |i: usize, y: Pixels| b.origin + point(SM + MD * i as f32, y);
            let color = |i: usize| t.git.graph[i % t.git.graph.len()];
            let mid = ROW * 0.5;
            let mut edge = |a, z, k| {
                let mut p = PathBuilder::stroke(HAIR * 1.6);
                p.move_to(a);
                p.line_to(z);
                if let Ok(path) = p.build() {
                    w.paint_path(path, color(k))
                }
            };
            for &(i, k) in &n.through {
                edge(at(i, Pixels::ZERO), at(i, ROW), k)
            }
            if n.lane >= graph::VISIBLE {
                return;
            }
            let center = at(n.lane, mid);
            if n.incoming {
                edge(at(n.lane, Pixels::ZERO), center, n.color)
            }
            for &(i, k) in &n.parents {
                if i < graph::VISIBLE {
                    edge(center, at(i, ROW), k)
                }
            }
            let radius = XS + HAIR;
            let bounds = Bounds::new(
                center - point(radius, radius),
                size(radius * 2., radius * 2.),
            );
            w.paint_quad(quad(
                bounds,
                radius,
                if r.parents.len() > 1 {
                    t.surface
                } else {
                    color(n.color)
                },
                HAIR * 2.,
                color(n.color),
                BorderStyle::Solid,
            ))
        },
    )
    .h(ROW)
    .w(width)
    .flex_none()
}
impl Shell {
    pub fn history_view(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let h = &self.history;
        if let Some(editor) = &h.editor {
            return self.resolve_view(editor, t, cx);
        }
        if let Some(d) = &h.desk {
            return self.desk_view(d, t, cx);
        }
        let q = &h.query;
        let weak = cx.weak_entity();
        let graph = !self.lib.data.review.history_list;
        let viewport = self.review.width.max(360.);
        let requested = self.lib.data.review.inspector_width;
        let inspector = if requested == 0 {
            viewport * 0.36
        } else {
            requested as f32
        }
        .clamp(232., 448.)
        .min(viewport * 0.5);
        let compact = viewport - inspector < 450.;
        let width = MD
            * h.rows
                .iter()
                .filter_map(|r| r.graph.as_ref())
                .map(|g| g.lane.max(g.parents.iter().map(|v| v.0).max().unwrap_or(0)))
                .max()
                .unwrap_or(0)
                .clamp(1, graph::VISIBLE - 1) as f32
            + LG;
        let list = uniform_list("timeline", h.rows.len(), move |range, _, cx| {
            let Some(view) = weak.upgrade() else {
                return vec![];
            };
            let h = &view.read(cx).history;
            range
                .filter_map(|i| {
                    let r = h.rows.get(i)?;
                    let refs = h.walk.as_ref().and_then(|v| v.decorations.get(&r.id));
                    let v = view.clone();
                    let menu = view.clone();
                    Some(
                        item(t, ("rev", i), h.selected == i, move |_, w, cx| {
                            v.update(cx, |s, cx| {
                                w.focus(&s.history.focus, cx);
                                s.select_history(i, 0, cx)
                            })
                        })
                        .on_mouse_down(MouseButton::Right, move |_, w, cx| {
                            menu.update(cx, |s, cx| {
                                w.focus(&s.history.focus, cx);
                                s.select_history(i, 0, cx);
                                s.history.inspector = Inspector::Actions;
                                cx.notify()
                            })
                        })
                        .w_full()
                        .gap(SM)
                        .px(SM)
                        .overflow_hidden()
                        .when(graph && r.graph.is_some(), |el| {
                            el.child(graph_cell(t, r.clone(), width))
                        })
                        .when(r.graph.as_ref().is_some_and(|g| g.clipped), |el| {
                            el.child("…")
                        })
                        .when(h.bisect_focus.as_ref() == Some(&r.id), |d| {
                            d.child(meta(t, "Bisect").text_color(t.warning))
                        })
                        .when_some(refs, |el, v| {
                            el.child(
                                meta(
                                    t,
                                    display(
                                        &v.iter()
                                            .take(2)
                                            .map(|x| {
                                                x.trim_start_matches("refs/heads/")
                                                    .trim_start_matches("refs/tags/")
                                                    .trim_start_matches("refs/remotes/")
                                            })
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                    ),
                                )
                                .max_w(SWATCH)
                                .truncate()
                                .text_color(t.accent)
                                .px(XS)
                                .rounded(XS)
                                .bg(t.secondary),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(display(&r.subject)),
                        )
                        .when(!compact, |el| {
                            el.child(meta(t, display(&r.author)).truncate().max_w(SWATCH))
                                .child(meta(t, r.committed.get(..10).unwrap_or("").to_owned()))
                        })
                        .child(meta(t, r.short.clone()).typeface(Type::Key)),
                    )
                })
                .collect()
        })
        .track_scroll(&h.scroll)
        .flex_1()
        .min_h_0();
        let scope = match &q.scope {
            Scope::Head => "HEAD",
            Scope::Local => "Local",
            Scope::Branches => "Branches",
            Scope::All => "All refs",
            Scope::Tip(_) => "Selected",
            Scope::Tags(_) => "Tags",
        };
        let mut bar = row()
            .flex_none()
            .h(BAR)
            .px(SM)
            .gap(XS)
            .when(!h.back.is_empty(), |el| {
                el.child(control(t, "Back", cx, |s, _, cx| {
                    if let Some(q) = s.history.back.pop() {
                        s.history.query = q;
                        s.history_page(true, cx)
                    }
                }))
            })
            .child(control(t, scope, cx, |s, _, cx| {
                let mut q = s.history.query.clone();
                q.scope = match q.scope {
                    Scope::Head => Scope::Local,
                    Scope::Local => Scope::Branches,
                    Scope::Branches => Scope::All,
                    Scope::All => Scope::Tags(String::new()),
                    _ => Scope::Head,
                };
                s.navigate(q, cx)
            }))
            .child(control(
                t,
                if q.first_parent {
                    "First parent"
                } else {
                    "All parents"
                },
                cx,
                |s, _, cx| {
                    let mut q = s.history.query.clone();
                    q.first_parent = !q.first_parent;
                    s.navigate(q, cx)
                },
            ))
            .child(div().min_w_0().flex_1().child(h.search.clone()))
            .child(control(t, "Inspect", cx, |s, w, cx| {
                s.timeline(super::Action::Investigate, w, cx)
            }))
            .child(control(t, "Bisect", cx, |s, w, cx| {
                s.timeline(super::Action::Bisect, w, cx)
            }))
            .child(control(t, "Find", cx, |s, w, cx| s.find_history(w, cx)))
            .child(control(t, "Reset", cx, |s, w, cx| {
                s.history.search.update(cx, |v, cx| v.clear(w, cx));
                s.navigate(Query::default(), cx)
            }));
        if !q.filtered() {
            bar = bar.child(control(
                t,
                if graph { "Graph" } else { "List" },
                cx,
                move |s, _, cx| {
                    s.lib.data.review.history_list = graph;
                    s.persist(cx)
                },
            ))
        }
        let mut foot = row().px(SM).flex_none().h(ROW).child(meta(
            t,
            if h.walk.as_ref().is_some_and(|v| v.cursor.more()) {
                format!("{} loaded · partial", h.rows.len())
            } else if h.offset == 0 {
                format!("{} loaded", h.rows.len())
            } else {
                format!("Showing {}–{}", h.offset + 1, h.offset + h.rows.len())
            },
        ));
        if h.busy {
            foot = foot
                .child(meta(t, "Loading…"))
                .child(control(t, "Cancel", cx, |s, _, _| {
                    let h = &mut s.history;
                    h.interrupt();
                    if h.walk.is_none() {
                        h.page.cancel()
                    }
                }))
        } else if h.walk.as_ref().is_some_and(|w| w.cursor.more()) {
            foot = foot.child(control(t, "Load older", cx, |s, _, cx| {
                s.history_page(false, cx)
            }))
        }
        if !h.hits.is_empty() {
            foot = foot
                .child(meta(t, format!("{} matches", h.hits.len())))
                .child(control(t, "Previous", cx, |s, _, cx| {
                    s.history_hit(true, cx)
                }))
                .child(control(t, "Next", cx, |s, _, cx| s.history_hit(false, cx)))
        } else if h.error.is_none() && viewport > 720. {
            foot = foot.child(spacer()).child(meta(
                t,
                if q.filtered() {
                    "Filtered · list only"
                } else {
                    "↑ ↓  Select     /  Search     Space  Actions     ↵  Diff"
                },
            ))
        }
        if let Some(e) = h.error {
            foot = foot.child(meta(t, e).text_color(t.warning).truncate())
        }
        let mut left = column().min_w_0().flex_1().gap_0().child(list);
        if h.rows.is_empty() && !h.busy {
            left = left.child(
                meta(
                    t,
                    if h.error.is_some() {
                        "History unavailable"
                    } else {
                        "No matching commits"
                    },
                )
                .p(LG),
            )
        }
        let mut body = row()
            .gap_0()
            .items_stretch()
            .min_h_0()
            .flex_1()
            .overflow_hidden()
            .child(left)
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if e.dragging()
                    && let Some((x, start)) = s.history.drag
                {
                    s.lib.data.review.inspector_width =
                        (start + f32::from(x - e.position.x)).clamp(232., 448.) as u16;
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.history.drag.take().is_some() {
                        s.persist(cx)
                    }
                }),
            );
        if h.selection.is_none() && h.busy && !h.rows.is_empty() {
            body = body.child(div().w(px(inspector)).bg(t.panel))
        }
        if let Some(sel) = &h.selection {
            body = body
                .child(
                    div()
                        .relative()
                        .w(HAIR)
                        .child(split_handle(t).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e: &MouseDownEvent, _, _| {
                                s.history.drag = Some((e.position.x, inspector))
                            }),
                        )),
                )
                .child(
                    div()
                        .relative()
                        .w(px(inspector))
                        .flex_none()
                        .max_w(DIALOG)
                        .bg(t.panel)
                        .border_l_1()
                        .border_color(t.divider)
                        .child(
                            self.inspector(sel, t, cx)
                                .track_focus(&h.details)
                                .border_1()
                                .border_color(t.panel)
                                .focus_visible(move |el| el.border_color(t.focus))
                                .absolute()
                                .inset_0()
                                .p(MD)
                                .id(("commit-detail", h.selected))
                                .overflow_y_scroll(),
                        ),
                )
        }
        let mut pane = column()
            .flex_1()
            .min_h_0()
            .gap_0()
            .child(bar)
            .child(divider(t));
        if q.filtered() || matches!(q.scope, Scope::Tip(_) | Scope::Tags(_)) {
            let mut filters = vec![];
            if let Scope::Tip(v) = &q.scope {
                filters.push(display(v))
            }
            if let Scope::Tags(v) = &q.scope {
                filters.push(format!("Local tags · {}", display(v)))
            }
            for (k, v) in [
                ("Message", &q.message),
                ("Author", &q.author),
                ("Since", &q.since),
                ("Until", &q.until),
                ("Path", &q.path),
            ] {
                if !v.is_empty() {
                    filters.push(format!("{k} · {}", display(v)))
                }
            }
            if let Some(f) = &q.content {
                filters.push(match f {
                    Content::Occurrences(v) => format!("Count changed · {}", display(v)),
                    Content::ChangedLines(v) => format!("Changed line · {}", display(v)),
                    Content::Lines(a, b) => format!("Line history · {a}–{b}"),
                })
            }
            if let Some(m) = q.merges {
                filters.push(if m { "Merges" } else { "Non-merges" }.into())
            }
            pane = pane.child(meta(t, filters.join("   /   ")).truncate().px(MD).py(XS))
        }
        pane.child(body).child(divider(t)).child(foot)
    }
    fn inspector(&self, sel: &Selection, t: Theme, cx: &Context<Self>) -> Div {
        let h = &self.history;
        let d = &sel.detail;
        let id = sel.id.clone();
        let mut panel = column().gap(SM).child(
            row()
                .child(
                    div()
                        .typeface(Type::Key)
                        .text_color(t.accent)
                        .child(id[..10].to_owned()),
                )
                .child(spacer())
                .child(control(t, "Copy ID", cx, move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(id.clone()))
                }))
                .child(control(
                    t,
                    if matches!(h.inspector, Inspector::Summary) {
                        "Actions"
                    } else {
                        "Details"
                    },
                    cx,
                    |s, _, _| {
                        s.history.inspector = if matches!(s.history.inspector, Inspector::Summary) {
                            Inspector::Actions
                        } else {
                            Inspector::Summary
                        }
                    },
                )),
        );
        match &h.inspector {
            Inspector::Create => {
                return panel
                    .child("New local tag")
                    .child(h.name.clone())
                    .child(h.message.clone())
                    .child(meta(t, "Leave the annotation empty for a lightweight tag."))
                    .child(control(t, "Create local tag", cx, |s, _, cx| {
                        s.edit_tag(cx)
                    }));
            }
            Inspector::Delete(tag) => {
                return panel
                    .child(format!("Delete local tag {}?", display(&tag.name)))
                    .child(meta(t, tag.raw.clone()))
                    .child(meta(
                        t,
                        "Remote tags are unaffected. Unreferenced objects can be lost.",
                    ))
                    .child(
                        control(t, "Confirm deletion", cx, |s, _, cx| s.edit_tag(cx))
                            .text_color(t.error),
                    );
            }
            Inspector::Actions => {
                for (label, kind) in [
                    ("Conflicting pick…", flux_git::conflict::Manual::CherryPick),
                    ("Conflicting revert…", flux_git::conflict::Manual::Revert),
                ] {
                    let id = sel.id.clone();
                    panel = panel.child(control(t, label, cx, move |s, _, cx| {
                        s.manual_preview(kind, id.clone(), cx)
                    }));
                }
                for (label, a) in [
                    ("Blame and history  I", super::Action::Investigate),
                    ("Bisect  G", super::Action::Bisect),
                    ("Interactive rebase…  R", super::Action::Rewrite),
                    ("Queue / remove commit", super::Action::Queue),
                    ("Cherry-pick…", super::Action::Pick),
                    ("Revert…", super::Action::Revert),
                    ("Soft reset…", super::Action::Soft),
                    ("Mixed reset…", super::Action::Mixed),
                ] {
                    panel =
                        panel.child(control(t, label, cx, move |s, w, cx| s.timeline(a, w, cx)));
                }
                panel = panel.child(meta(
                    t,
                    format!(
                        "{} queued · pick and revert in queue order",
                        self.history.queue.len()
                    ),
                ));
                for (label, a) in [
                    ("Create branch here", BranchAction::Create),
                    ("Review detached checkout", BranchAction::Detach),
                ] {
                    let key = sel.id.clone();
                    panel = panel.child(control(t, label, cx, move |s, w, cx| {
                        s.branch_at(a, key.clone(), w, cx)
                    }))
                }
                let id = sel.id.clone();
                let pick = sel.id.clone();
                panel = panel.child(control(t, "Find stack at this tip", cx, move |s, w, cx| {
                    s.stacks(false, Some(pick.clone()), w, cx)
                }));
                let oid = sel.id.clone();
                panel = panel.child(control(t, "New worktree here…", cx, move |s, w, cx| {
                    s.worktrees(
                        false,
                        Some(crate::worktrees::Origin::At(oid.clone())),
                        w,
                        cx,
                    )
                }));
                let msg = d.message.clone();
                return panel
                    .child(control(t, "Copy message", cx, move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(msg.clone()))
                    }))
                    .child(control(t, "New local tag", cx, |s, w, cx| {
                        s.timeline(super::Action::Tag, w, cx)
                    }))
                    .child(control(
                        t,
                        if h.pin.is_some() {
                            "Clear comparison base"
                        } else {
                            "Pin comparison base"
                        },
                        cx,
                        move |s, _, _| {
                            s.history.pin = if s.history.pin.is_some() {
                                None
                            } else {
                                Some(id.clone())
                            }
                        },
                    ))
                    .child(meta(
                        t,
                        h.pin
                            .as_ref()
                            .map_or("Base · HEAD".into(), |v| format!("Base · {}", &v[..10])),
                    ))
                    .child(control(t, "Compare directly", cx, |s, _, cx| {
                        s.compare_history(false, cx)
                    }))
                    .child(control(t, "Compare from merge base", cx, |s, _, cx| {
                        s.compare_history(true, cx)
                    }));
            }
            Inspector::Tree(dir, items) => {
                let tree = d.tree.clone();
                panel = panel
                    .child(control(t, "Tree root", cx, move |s, _, cx| {
                        s.tree(PathBuf::new(), tree.clone(), cx)
                    }))
                    .child(meta(t, display(&dir.to_string_lossy())));
                for (i, e) in items.iter().take(256).enumerate() {
                    let label = format!("{:06o}  {}", e.mode, display(&e.name.to_string_lossy()));
                    let path = dir.join(&e.name);
                    panel = panel.child(
                        row()
                            .child(
                                action(
                                    t,
                                    ("tree", i),
                                    cx.listener(move |s, _, _, cx| {
                                        let h = &s.history;
                                        if let Inspector::Tree(dir, items) = &h.inspector
                                            && let Some(e) = items.get(i)
                                            && let Some(w) = &h.walk
                                            && let Some(sel) = &h.selection
                                        {
                                            if e.mode == 0o40000 {
                                                s.tree(dir.join(&e.name), e.id.clone(), cx)
                                            } else if let Ok(v) =
                                                w.catalog.preview_file(&sel.id, dir, e)
                                            {
                                                s.show_delta(Arc::new(v), 0, cx)
                                            }
                                        }
                                    }),
                                )
                                .justify_start()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(label)),
                            )
                            .when(path.to_str().is_some() && e.mode != 0o40000, |el| {
                                el.child(
                                    action(
                                        t,
                                        ("tree-path", i),
                                        cx.listener(move |s, _, _, cx| {
                                            s.navigate(
                                                Query {
                                                    scope: s.history.query.scope.clone(),
                                                    path: path.to_string_lossy().into_owned(),
                                                    ..Default::default()
                                                },
                                                cx,
                                            )
                                        }),
                                    )
                                    .child(Icon::History.draw(t.accent)),
                                )
                            }),
                    );
                }
                return panel.when(items.len() > 256, |el| {
                    el.child("Showing first 256 entries")
                });
            }
            Inspector::Summary => {}
        }
        let tree = d.tree.clone();
        panel = panel
            .child(
                div().typeface(Type::Heading).child(display(
                    &d.message
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(384)
                        .collect::<String>(),
                )),
            )
            .child(meta(t, identity(&d.author)))
            .child(meta(
                t,
                format!(
                    "Authored   {}",
                    h.rows[h.selected].authored.replace('T', " ")
                ),
            ))
            .when(d.committer != d.author, |el| {
                el.child(meta(
                    t,
                    format!(
                        "Committed by {}   {}",
                        identity(&d.committer),
                        h.rows[h.selected].committed.replace('T', " ")
                    ),
                ))
            })
            .child(meta(
                t,
                if d.signature {
                    "Signature present · unverified"
                } else {
                    "No signature header"
                },
            ));
        if d.parents.len() != h.rows[h.selected].parents.len() {
            panel = panel.child(
                meta(t, "History boundary · parents may be unavailable").text_color(t.warning),
            )
        }
        for line in d.message.lines().skip(1).take(32) {
            panel = panel.child(meta(
                t,
                display(&line.chars().take(512).collect::<String>()),
            ))
        }
        if d.message.lines().nth(33).is_some() {
            panel = panel.child(meta(t, "Message shortened · copy full text in Actions"))
        }
        if let Some(refs) = h.walk.as_ref().and_then(|w| w.decorations.get(&sel.id)) {
            for r in refs.iter().take(12) {
                let target = r.clone();
                panel = panel.child(
                    action(
                        t,
                        SharedString::from(r.clone()),
                        cx.listener(move |s, _, _, cx| {
                            s.navigate(
                                Query {
                                    scope: if target == "HEAD" {
                                        Scope::Head
                                    } else {
                                        Scope::Tip(target.clone())
                                    },
                                    ..Default::default()
                                },
                                cx,
                            )
                        }),
                    )
                    .justify_start()
                    .child(meta(t, display(r)).text_color(t.accent).truncate()),
                )
            }
        }
        for (i, tag) in d.tags.iter().enumerate() {
            let label = display(&tag.name);
            let tag = tag.clone();
            panel = panel
                .child(meta(t, format!("Local tag · {}", tag.raw)))
                .child(meta(
                    t,
                    tag.annotation
                        .as_deref()
                        .map(|v| {
                            let (head, msg) = v.split_once("\n\n").unwrap_or((v, ""));
                            let tagger = head
                                .lines()
                                .find_map(|l| l.strip_prefix("tagger "))
                                .unwrap_or("");
                            format!(
                                "Annotated · {} · {}{}",
                                display(tagger),
                                display(msg.lines().next().unwrap_or("")),
                                if msg.contains("-----BEGIN ") {
                                    " · signature unverified"
                                } else {
                                    ""
                                }
                            )
                        })
                        .unwrap_or_else(|| "Lightweight".into()),
                ))
                .child(
                    action(
                        t,
                        ("delete-tag", i),
                        cx.listener(move |s, _, _, cx| {
                            s.history.inspector = Inspector::Delete(tag.clone());
                            cx.notify()
                        }),
                    )
                    .child(format!("Delete {}…", label)),
                )
        }
        panel = panel.child(divider(t)).child(
            row()
                .child(control(t, "Browse tree", cx, move |s, _, cx| {
                    s.tree(PathBuf::new(), tree.clone(), cx)
                }))
                .child(meta(t, format!("Parents · {}", d.parents.len()))),
        );
        for (i, p) in d.parents.iter().enumerate() {
            let key = p.clone();
            panel = panel.child(
                row()
                    .child(
                        action(
                            t,
                            ("parent", i),
                            cx.listener(move |s, _, _, cx| {
                                s.navigate(
                                    Query {
                                        scope: Scope::Tip(key.clone()),
                                        ..Default::default()
                                    },
                                    cx,
                                )
                            }),
                        )
                        .child(format!("↑ {}", &p[..10])),
                    )
                    .child(
                        item(
                            t,
                            ("base", i),
                            i == sel.parent,
                            cx.listener(move |s, _, _, cx| {
                                s.select_history(s.history.selected, i, cx)
                            }),
                        )
                        .child("Base"),
                    ),
            )
        }
        for (i, r) in h
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.parents.contains(&sel.id))
            .take(8)
        {
            panel = panel.child(
                action(
                    t,
                    ("child", i),
                    cx.listener(move |s, _, _, cx| s.select_history(i, 0, cx)),
                )
                .child(format!("↓ {} · loaded child", r.short)),
            )
        }
        let Ok(v) = &sel.files else {
            return panel.child(meta(t, "Parent comparison unavailable"));
        };
        panel = panel
            .child(divider(t))
            .child(meta(t, format!("Changed files · {}", v.files.len())));
        for (i, f) in v.files.iter().take(100).enumerate() {
            let v = v.clone();
            let path = f.path.clone();
            panel = panel.child(
                row()
                    .child(
                        action(
                            t,
                            ("file", i),
                            cx.listener(move |s, _, w, cx| {
                                w.focus(&s.history.focus, cx);
                                s.show_delta(v.clone(), i, cx)
                            }),
                        )
                        .when(i == 0, |el| el.track_focus(&h.files))
                        .justify_start()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(format!(
                            "{:?}  {}",
                            f.change,
                            display(&f.path.to_string_lossy())
                        ))),
                    )
                    .when_some(path.to_str().map(String::from), |el, name| {
                        el.child(
                            action(
                                t,
                                ("origin", i),
                                cx.listener(move |s, _, w, cx| {
                                    s.investigate(false, Some(name.clone()), w, cx)
                                }),
                            )
                            .child("Blame"),
                        )
                    })
                    .when(path.to_str().is_some(), |el| {
                        el.child(
                            action(
                                t,
                                ("trace", i),
                                cx.listener(move |s, _, _, cx| {
                                    s.navigate(
                                        Query {
                                            scope: s.history.query.scope.clone(),
                                            path: path.to_string_lossy().into_owned(),
                                            ..Default::default()
                                        },
                                        cx,
                                    )
                                }),
                            )
                            .child(Icon::History.draw(t.accent)),
                        )
                    }),
            )
        }
        panel.when(v.files.len() > 100, |el| {
            el.child(meta(t, "Open a diff for the complete list"))
        })
    }
}
