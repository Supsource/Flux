//! Native library views and management overlays.
use super::*;
impl Shell {
    #[cfg(not(feature = "gallery"))]
    pub fn command_row(&self, cmd: Command, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let e = crate::commands::COMMANDS.iter().find(|e| e.command == cmd);
        let (name, icon, hint) = e.map_or(("Repository", Icon::Repository, ""), |e| {
            (e.name, e.icon, e.hint)
        });
        item(
            t,
            name,
            false,
            cx.listener(move |s, _, w, cx| s.execute(cmd, w, cx)),
        )
        .child(icon.draw(t.subtle))
        .child(name)
        .child(spacer())
        .when(!hint.is_empty(), |el| el.child(shortcut(t, hint)))
    }
    pub fn notice(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let mut el = column().gap_0().flex_none();
        if self.lib.job.is_some() {
            el = el.child(
                row()
                    .px(MD)
                    .bg(t.panel)
                    .child(spinner(t.accent, "writing", cx.reduce_motion()))
                    .child(
                        if self.lib.job.as_ref().is_some_and(|c| c.check().is_err()) {
                            "Cancelling…"
                        } else {
                            match self.lib.stage {
                                Stage::Checking => "Checking destination…",
                                Stage::Cloning => "Cloning repository and checking out files…",
                                Stage::Initializing => "Creating repository…",
                                Stage::Validating => "Validating repository…",
                            }
                        },
                    )
                    .child(spacer())
                    .child(
                        action(
                            t,
                            "cancel-write",
                            cx.listener(|s, _, _, cx| {
                                s.lib.cancel();
                                cx.notify()
                            }),
                        )
                        .child("Cancel"),
                    ),
            )
        }
        if let Some(text) = &self.lib.message {
            el = el.child(
                row()
                    .px(MD)
                    .bg(t.panel)
                    .child(Icon::Bell.draw(t.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .typeface(Type::Meta)
                            .py(XS)
                            .child(text.clone()),
                    )
                    .child(icon_button(
                        t,
                        Icon::Close,
                        "Dismiss notice",
                        cx.listener(|s, _, _, cx| {
                            s.lib.message = None;
                            cx.notify()
                        }),
                    )),
            )
        }
        el
    }
    #[cfg(not(feature = "gallery"))]
    pub fn tab_strip(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        if self.lib.data.tabs.is_empty() {
            return div();
        }
        let mut bar = tabs(t).flex_none().overflow_x_scroll().px(SM).h(ROW);
        for &id in &self.lib.data.tabs {
            let e = &self.lib.data.entries[&id];
            let active = self.lib.data.active == Some(id);
            bar = bar.child(
                row()
                    .gap_0()
                    .flex_none()
                    .child(tab(
                        t,
                        ("tab", id as usize),
                        e.name(),
                        active,
                        cx.listener(move |s, _, _, cx| s.select_repo(id, cx)),
                    ))
                    .child(
                        action(
                            t,
                            ("close-tab", id as usize),
                            cx.listener(move |s, _, _, cx| s.close_id(id, cx)),
                        )
                        .aria_label("Close tab")
                        .px_0()
                        .w(LINE)
                        .child(Icon::Close.draw(t.subtle)),
                    ),
            )
        }
        div().min_w_0().child(bar)
    }
    #[cfg(not(feature = "gallery"))]
    pub fn sidebar(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let r = &self.lib.data;
        let ids = self.lib.visible.clone();
        let mut side = column()
            .size_full()
            .gap(XS)
            .p(SM)
            .child(
                row()
                    .gap_0()
                    .child(div().flex_1().typeface(Type::Label).child("Repositories"))
                    .child(icon_button(
                        t,
                        Icon::Folder,
                        "Open repository",
                        cx.listener(|s, _, _, cx| s.choose_repository(cx)),
                    ))
                    .child(icon_button(
                        t,
                        Icon::Pull,
                        "Clone repository",
                        cx.listener(|s, _, w, cx| s.show(Panel::Clone, w, cx)),
                    ))
                    .child(icon_button(
                        t,
                        Icon::Repository,
                        "Create repository",
                        cx.listener(|s, _, w, cx| s.show(Panel::Create, w, cx)),
                    )),
            )
            .child(self.lib.filter.clone());
        side = side.child(
            row()
                .gap_0()
                .child(
                    action(
                        t,
                        "collapse",
                        cx.listener(|s, _, _, cx| {
                            s.lib.data.collapsed ^= true;
                            s.persist(cx)
                        }),
                    )
                    .px_0()
                    .child(if r.collapsed { Icon::Right } else { Icon::Down }.draw(t.subtle)),
                )
                .child(
                    action(
                        t,
                        "sort",
                        cx.listener(|s, _, _, cx| {
                            s.lib.data.sort = match s.lib.data.sort {
                                Sort::Recent => Sort::Favorites,
                                Sort::Favorites => Sort::Name,
                                Sort::Name => Sort::Added,
                                Sort::Added => Sort::Recent,
                            };
                            s.persist(cx)
                        }),
                    )
                    .typeface(Type::Meta)
                    .child(match r.sort {
                        Sort::Recent => "Recent",
                        Sort::Favorites => "Favorites",
                        Sort::Name => "All · A–Z",
                        Sort::Added => "Added",
                    }),
                )
                .child(spacer())
                .child(icon_button(
                    t,
                    Icon::Settings,
                    "Repository groups",
                    cx.listener(|s, _, w, cx| s.show(Panel::Group, w, cx)),
                )),
        );
        if let Some(common) = r
            .active
            .and_then(|id| r.entries.get(&id))
            .and_then(|e| e.family.as_ref())
        {
            let path = std::path::Path::new(common);
            let name = if path.ends_with(".git") {
                path.parent().unwrap_or(path)
            } else {
                path
            };
            side = side.child(
                row()
                    .gap(XS)
                    .child(
                        action(
                            t,
                            "family-only",
                            cx.listener(|s, _, _, cx| {
                                s.lib.data.family_only = !s.lib.data.family_only;
                                s.persist(cx)
                            }),
                        )
                        .px(SM)
                        .flex_1()
                        .justify_start()
                        .child(Icon::Branch.draw(t.accent))
                        .child(div().typeface(Type::Meta).truncate().child(format!(
                            "{}  ·  {}",
                            if r.family_only { "Family" } else { "Filter" },
                            crate::repository::display(
                                &name.file_name().unwrap_or_default().to_string_lossy()
                            )
                        )))
                        .when(r.family_only, |e| e.bg(t.selected))
                        .tooltip(tooltip(
                            t,
                            "Show only registered members of this repository family",
                        )),
                    )
                    .child(
                        action(
                            t,
                            "family-manager",
                            cx.listener(|s, _, w, cx| s.worktrees(false, None, w, cx)),
                        )
                        .px(SM)
                        .typeface(Type::Meta)
                        .child("Worktrees"),
                    ),
            );
        }
        if r.collapsed {
            return side;
        }
        if ids.is_empty() {
            return side.child(div().p(SM).typeface(Type::Meta).text_color(t.muted).child(
                if r.entries.is_empty() {
                    "No repositories yet"
                } else {
                    "No matches"
                },
            ));
        }
        let weak = cx.weak_entity();
        side.child(
            uniform_list("repositories", ids.len(), move |range, _, cx| {
                let Some(view) = weak.upgrade() else {
                    return Vec::new();
                };
                ids[range]
                    .iter()
                    .map(|&id| {
                        let s = view.read(cx);
                        let e = &s.lib.data.entries[&id];
                        let active = s.lib.data.active == Some(id);
                        let label = e.name();
                        let missing = s.lib.missing.contains(&id);
                        let v = view.clone();
                        let ctx = view.clone();
                        item(t, ("repo", id as usize), active, move |_, _, cx| {
                            v.update(cx, |s, cx| s.select_repo(id, cx))
                        })
                        .w_full()
                        .aria_label(label.clone())
                        .on_mouse_down(MouseButton::Right, move |_, w, cx| {
                            cx.stop_propagation();
                            ctx.update(cx, |s, cx| s.show(Panel::Edit(id), w, cx))
                        })
                        .child(if missing {
                            Icon::Warning.draw(t.warning)
                        } else if e.favorite {
                            Icon::Star.draw(t.accent)
                        } else {
                            Icon::Repository.draw(if active { t.accent } else { t.muted })
                        })
                        .child(div().truncate().flex_1().child(label))
                        .when(!e.group.is_empty(), |el| {
                            el.child(
                                div()
                                    .max_w(MARK)
                                    .truncate()
                                    .typeface(Type::Meta)
                                    .text_color(t.subtle)
                                    .child(e.group.clone()),
                            )
                        })
                    })
                    .collect()
            })
            .flex_1()
            .min_h_0(),
        )
    }
    fn toggle(
        &self,
        t: Theme,
        index: usize,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        choice(
            t,
            label,
            Choice::Checkbox,
            self.lib.flags[index],
            cx.listener(move |s, _, _, cx| {
                s.lib.flags[index] ^= true;
                cx.notify()
            }),
        )
        .justify_start()
    }
    pub fn library_dialog(&self, p: Panel, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let (title, submit) = match p {
            Panel::Switch => ("Switch repository", "Open"),
            Panel::Path => ("Open by path", "Open"),
            Panel::Create => ("Create repository", "Create"),
            Panel::Clone => ("Clone repository", "Clone"),
            Panel::Edit(_) => ("Organize repository", "Save"),
            Panel::Remove(_) => ("Remove from Flux?", "Remove"),
            #[cfg(not(feature = "gallery"))]
            Panel::Group => ("Repository groups", "Add group"),
        };
        let mut el = dialog(t, title)
            .track_focus(&self.lib.modal)
            .max_h(relative(0.92))
            .overflow_y_scroll()
            .gap(SM)
            .child(
                row()
                    .child(Icon::Repository.draw(t.accent))
                    .child(div().typeface(Type::Heading).child(title))
                    .child(spacer())
                    .child(icon_button(
                        t,
                        Icon::Close,
                        "Dismiss",
                        cx.listener(|s, _, w, cx| s.dismiss(w, cx)),
                    )),
            );
        let field = |i: usize, label: &'static str| {
            column()
                .gap(XS)
                .child(div().typeface(Type::Meta).text_color(t.subtle).child(label))
                .child(self.lib.fields[i].clone())
        };
        match p {
            Panel::Switch => {
                el = el.child(field(0, "Search by name, group or path"));
                let ids = self.matches(cx);
                if ids.is_empty() {
                    el = el.child("No matching repositories")
                }
                for (i, &id) in ids
                    .iter()
                    .enumerate()
                    .skip(self.index.saturating_sub(5))
                    .take(7)
                {
                    let e = &self.lib.data.entries[&id];
                    el = el.child(
                        item(
                            t,
                            ("switch", id as usize),
                            i == self.index,
                            cx.listener(move |s, _, w, cx| {
                                s.dismiss(w, cx);
                                s.select_repo(id, cx)
                            }),
                        )
                        .child(
                            if e.favorite {
                                Icon::Star
                            } else {
                                Icon::Repository
                            }
                            .draw(t.subtle),
                        )
                        .child(div().max_w(MENU).truncate().child(e.name()))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .typeface(Type::Meta)
                                .text_color(t.muted)
                                .child(e.root.to_string_lossy().into_owned()),
                        ),
                    )
                }
                return el.child(divider(t)).child(
                    div()
                        .typeface(Type::Meta)
                        .text_color(t.subtle)
                        .child("↑ ↓   Navigate      ↵   Open      Esc   Dismiss"),
                );
            }
            Panel::Path => el = el.child(field(0, "Local file or folder")),
            #[cfg(not(feature = "gallery"))]
            Panel::Group => {
                el = el
                    .child(field(0, "New group"))
                    .child(field(1, "Rename selected group to"))
                    .child(
                        div()
                            .typeface(Type::Meta)
                            .text_color(t.subtle)
                            .child("Removing a group keeps all repositories."),
                    );
                for (i, group) in self.lib.data.groups.iter().enumerate() {
                    let g = group.clone();
                    let old = g.clone();
                    el = el.child(
                        row()
                            .child(div().flex_1().truncate().child(group.clone()))
                            .child(
                                action(
                                    t,
                                    ("rename", i),
                                    cx.listener(move |s, _, _, cx| {
                                        let name = s.lib.fields[1].read(cx).value().trim();
                                        if !name.is_empty() {
                                            s.lib.data.group(&old, name);
                                            s.persist(cx)
                                        }
                                    }),
                                )
                                .child("Rename"),
                            )
                            .child(
                                action(
                                    t,
                                    ("delete-group", i),
                                    cx.listener(move |s, _, _, cx| {
                                        s.lib.data.group(&g, "");
                                        s.persist(cx)
                                    }),
                                )
                                .child("Remove"),
                            ),
                    )
                }
            }
            Panel::Edit(id) => {
                let Some(e) = self.lib.data.entries.get(&id) else {
                    return el;
                };
                el = el
                    .child(
                        div()
                            .truncate()
                            .text_color(t.subtle)
                            .child(e.root.to_string_lossy().into_owned()),
                    )
                    .child(field(0, "Display name · blank uses folder name"))
                    .child(field(
                        1,
                        "Group · type a new name or leave blank to ungroup",
                    ));
                for (i, g) in self.lib.data.groups.iter().enumerate() {
                    let g = g.clone();
                    el = el.child(
                        action(
                            t,
                            ("group", i),
                            cx.listener(move |s, _, w, cx| {
                                s.lib.fields[1].update(cx, |f, cx| f.set_value(&g, w, cx))
                            }),
                        )
                        .child(div().truncate().child(self.lib.data.groups[i].clone())),
                    )
                }
                el = el.child(
                    row()
                        .child(
                            action(
                                t,
                                "favorite",
                                cx.listener(move |s, _, _, cx| s.favorite(id, cx)),
                            )
                            .child(if e.favorite {
                                "Unfavorite"
                            } else {
                                "Favorite"
                            }),
                        )
                        .child(
                            action(
                                t,
                                "relocate",
                                cx.listener(move |s, _, w, cx| s.browse(Some(id), w, cx)),
                            )
                            .child("Locate…"),
                        )
                        .child(
                            action(
                                t,
                                "remove",
                                cx.listener(move |s, _, w, cx| s.show(Panel::Remove(id), w, cx)),
                            )
                            .text_color(t.error)
                            .child("Remove from Flux"),
                        ),
                );
                if let Some(i) = self.lib.data.tabs.iter().position(|&v| v == id)
                    && i > 0
                {
                    el = el.child(
                        action(
                            t,
                            "move-left",
                            cx.listener(move |s, _, _, cx| {
                                if let Some(index) = s.lib.data.tabs.iter().position(|&v| v == id)
                                    && index > 0
                                {
                                    s.lib.data.tabs.swap(index, index - 1);
                                }
                                s.persist(cx)
                            }),
                        )
                        .child("Move tab left"),
                    )
                }
            }
            Panel::Remove(id) => {
                if let Some(e) = self.lib.data.entries.get(&id) {
                    el = el.child(div().truncate().child(e.name())).child(
                        "Only the library entry and tab will be removed. Files stay on disk.",
                    )
                }
            }
            Panel::Create | Panel::Clone => {
                if p == Panel::Clone {
                    #[cfg(not(feature = "gallery"))]
                    {
                        el = el.child(
                            action(
                                t,
                                "github-browse",
                                cx.listener(|s, _, w, cx| s.open_accounts(w, cx)),
                            )
                            .child(Icon::Account.draw(t.subtle))
                            .child("Browse GitHub accounts…"),
                        );
                    }
                    if let Some((_, url, login, _)) = &self.lib.selected_account {
                        el = el.child(div().truncate().child(format!("@{login}  ·  {url}")))
                    } else {
                        el = el.child(field(3, "HTTPS, SSH or local path · omit credentials"))
                    }
                }
                el = el.child(field(0, "Repository folder name")).child(
                    row()
                        .items_end()
                        .child(field(1, "Destination parent").flex_1().min_w_0())
                        .child(
                            button(
                                t,
                                "browse",
                                Variant::Secondary,
                                State::Enabled,
                                cx.listener(|s, _, w, cx| s.browse(None, w, cx)),
                            )
                            .child("Browse…"),
                        ),
                );
                let path = PathBuf::from(self.lib.fields[1].read(cx).value())
                    .join(self.lib.fields[0].read(cx).value());
                el = el.child(
                    div()
                        .typeface(Type::Meta)
                        .text_color(t.subtle)
                        .truncate()
                        .child(format!("Destination  {}", path.display())),
                );
                if p == Panel::Create {
                    el = el
                        .child(field(2, "Initial branch"))
                        .child(self.toggle(t, 0, "Create README.md", cx))
                        .child(
                            row()
                                .child(
                                    action(
                                        t,
                                        "ignore",
                                        cx.listener(|s, _, _, cx| {
                                            s.lib.ignore = (s.lib.ignore + 1) % 7;
                                            cx.notify()
                                        }),
                                    )
                                    .child(Icon::Right.draw(t.subtle))
                                    .child(format!(
                                        ".gitignore · {}",
                                        ["None", "Rust", "Node", "Python", "Go", "Java", "General"]
                                            [self.lib.ignore]
                                    )),
                                )
                                .child(
                                    action(
                                        t,
                                        "license",
                                        cx.listener(|s, _, _, cx| {
                                            s.lib.license = (s.lib.license + 1) % 3;
                                            cx.notify()
                                        }),
                                    )
                                    .child(Icon::Right.draw(t.subtle))
                                    .child(format!(
                                        "License · {}",
                                        ["None", "MIT", "ISC"][self.lib.license]
                                    )),
                                ),
                        )
                        .child(self.toggle(
                            t,
                            1,
                            "Initialize existing folder · never replace files",
                            cx,
                        ))
                        .child(self.toggle(
                            t,
                            2,
                            "Allow nested repository with independent history",
                            cx,
                        ));
                } else {
                    el = el.child(self.toggle(t, 3, "Advanced clone options", cx));
                    if self.lib.flags[3] {
                        el = el
                            .child(field(2, "Branch · blank uses remote default"))
                            .child(self.toggle(t, 4, "Shallow clone · latest commit only", cx))
                    }
                }
            }
        }
        let blank = |i: usize| self.lib.fields[i].read(cx).value().trim().is_empty();
        let disabled = match p {
            Panel::Create => blank(0) || blank(1) || blank(2) || self.lib.busy(),
            Panel::Clone => blank(0) || blank(1) || blank(3) || self.lib.busy(),
            Panel::Path => blank(0),
            _ => false,
        };
        el.child(divider(t)).child(
            row()
                .justify_end()
                .child(
                    action(t, "cancel", cx.listener(|s, _, w, cx| s.dismiss(w, cx)))
                        .child("Cancel"),
                )
                .child(
                    button(
                        t,
                        "submit",
                        if matches!(p, Panel::Remove(_)) {
                            Variant::Destructive
                        } else {
                            Variant::Primary
                        },
                        if disabled {
                            State::Disabled
                        } else {
                            State::Enabled
                        },
                        cx.listener(move |s, _, w, cx| s.submit(p, w, cx)),
                    )
                    .child(submit),
                ),
        )
    }
}
