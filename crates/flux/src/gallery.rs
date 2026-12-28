//! Development-only, uses an in-memory session.
use crate::{
    Session,
    commands::*,
    shell::{Overlay, Shell},
};
use flux_ui::*;
use gpui::{prelude::*, *};

const PAGES: [(&str, Icon); 3] = [
    ("Controls", Icon::Settings),
    ("Foundations", Icon::Flux),
    ("Virtual list", Icon::History),
];
const CHOICES: [&str; 3] = ["Compact", "Standard", "Relaxed"];
pub struct Gallery {
    page: usize,
    checked: bool,
    radio: bool,
    enabled: bool,
    toggled: bool,
    expanded: bool,
    tab_open: bool,
    pub(crate) selected: usize,
    notice: bool,
    pub(crate) fields: [Entity<Input>; 3],
    record: usize,
}
impl Gallery {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let fields = [
            (Field::Single, "Display name"),
            (Field::Search, "Filter icons"),
            (Field::Multi, "Write a note…"),
        ]
        .map(|(kind, label)| cx.new(|cx| Input::new(kind, label, cx)));
        for f in &fields {
            cx.subscribe(f, |_, _, _: &Edited, cx| cx.notify()).detach()
        }
        Self {
            page: 0,
            checked: true,
            radio: false,
            enabled: true,
            toggled: false,
            expanded: true,
            tab_open: true,
            selected: 0,
            notice: false,
            fields,
            record: 0,
        }
    }
}
impl Shell {
    pub(crate) fn navigation(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        column()
            .p(SM)
            .child(
                tree_item(
                    t,
                    "sections",
                    0,
                    self.gallery.expanded,
                    cx.listener(|s, _, _, cx| {
                        s.gallery.expanded ^= true;
                        cx.notify()
                    }),
                )
                .aria_label("Design system")
                .child("Design system"),
            )
            .when(self.gallery.expanded, |el| {
                el.children(PAGES.iter().enumerate().map(|(i, &(label, icon))| {
                    item(
                        t,
                        label,
                        self.gallery.page == i,
                        cx.listener(move |s, _, _, cx| {
                            s.gallery.page = i;
                            s.gallery.tab_open = true;
                            cx.notify()
                        }),
                    )
                    .child(icon.draw(if i == self.gallery.page {
                        t.accent
                    } else {
                        t.subtle
                    }))
                    .aria_label(label)
                    .child(label)
                }))
            })
    }
    pub(crate) fn dropdown(&self, t: Theme, focus: &[FocusHandle], cx: &mut Context<Self>) -> Div {
        column()
            .w(MENU)
            .children(CHOICES.iter().enumerate().map(|(i, &name)| {
                item(
                    t,
                    ("select", i),
                    self.gallery.selected == i,
                    cx.listener(move |s, _, w, cx| {
                        s.gallery.selected = i;
                        s.dismiss(w, cx)
                    }),
                )
                .track_focus(&focus[i])
                .role(Role::MenuItem)
                .aria_label(name)
                .child(name)
            }))
    }
    pub(crate) fn confirm(
        &self,
        t: Theme,
        focus: &[FocusHandle],
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        dialog(t, "Clear fields")
            .child(header(t, "Clear all gallery fields?"))
            .child(
                row()
                    .justify_end()
                    .child(
                        action(t, "cancel", cx.listener(|s, _, w, cx| s.dismiss(w, cx)))
                            .track_focus(&focus[0])
                            .aria_label("Cancel")
                            .child("Cancel"),
                    )
                    .child(
                        button(
                            t,
                            "clear",
                            Variant::Destructive,
                            State::Enabled,
                            cx.listener(|s, _, w, cx| {
                                for field in &s.gallery.fields {
                                    field.update(cx, |f, cx| f.clear(w, cx))
                                }
                                s.dismiss(w, cx)
                            }),
                        )
                        .track_focus(&focus[1])
                        .aria_label("Clear fields")
                        .child("Clear fields"),
                    ),
            )
    }
    pub(crate) fn showcase(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let page = self.gallery.page;
        let a = cx.global::<Session>().preferences.appearance;
        let nav = tabs(t)
            .h(BAR)
            .flex_none()
            .px(SM)
            .children(
                PAGES
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != 2 || self.gallery.tab_open)
                    .map(|(i, &(label, _))| {
                        tab(
                            t,
                            label,
                            label,
                            page == i,
                            cx.listener(move |s, _, _, cx| {
                                s.gallery.page = i;
                                cx.notify()
                            }),
                        )
                    }),
            )
            .when(self.gallery.tab_open, |el| {
                el.child(icon_button(
                    t,
                    Icon::Close,
                    "Close list",
                    cx.listener(|s, _, _, cx| {
                        s.gallery.tab_open = false;
                        if s.gallery.page == 2 {
                            s.gallery.page = 0
                        };
                        cx.notify()
                    }),
                ))
            });
        let mut body = column().flex_1().min_w_0().gap_0().child(nav);
        if page == 2 {
            let selected = self.gallery.record;
            let weak = cx.weak_entity();
            return body.child(
                uniform_list("rows", 10000, move |range, _, _| {
                    range
                        .map(|i| {
                            let weak = weak.clone();
                            item(t, ("sample", i), selected == i, move |_, _, cx| {
                                let _ = weak.update(cx, |s, cx| {
                                    s.gallery.record = i;
                                    cx.notify()
                                });
                            })
                            .debug_selector(move || format!("sample-{i}"))
                            .child(Icon::File.draw(t.muted))
                            .child(format!("Sample row {:05}", i + 1))
                        })
                        .collect()
                })
                .flex_1(),
            );
        }
        let content = column()
            .p(XL)
            .gap(LG)
            .child(
                row()
                    .flex_wrap()
                    .child(crumb(
                        t,
                        "Gallery",
                        cx.listener(|s, _, _, cx| {
                            s.gallery.page = 0;
                            cx.notify()
                        }),
                    ))
                    .child(div().typeface(Type::Heading).child(PAGES[page].0))
                    .child(spacer())
                    .child(segments(t).children(THEMES.iter().map(|&(theme, _)| {
                        segment(
                            t,
                            theme.label(),
                            a == theme,
                            cx.listener(move |s, _, w, cx| s.execute(Command::Theme(theme), w, cx)),
                        )
                        .child(theme.label())
                    }))),
            )
            .child(if page == 0 {
                self.controls_page(t, cx)
            } else {
                self.tokens_page(t, cx)
            });
        body = body.child(scroll(("page", page)).child(content));
        body.when(self.gallery.notice, |el| {
            el.child(
                div()
                    .absolute()
                    .bottom(MD)
                    .right(MD)
                    .child(toast(t, "Changes saved").child(icon_button(
                        t,
                        Icon::Close,
                        "Dismiss",
                        cx.listener(|s, _, _, cx| {
                            s.gallery.notice = false;
                            cx.notify()
                        }),
                    ))),
            )
        })
    }
    fn controls_page(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let g = &self.gallery;
        let invalid = g.fields[0].read(cx).value().trim().is_empty();
        let section = |name| column().gap(SM).child(header(t, name));
        column()
            .gap(LG)
            .child(
                section("Buttons").child(
                    row()
                        .flex_wrap()
                        .child(
                            button(
                                t,
                                "save",
                                Variant::Primary,
                                State::Enabled,
                                cx.listener(|s, _, _, cx| {
                                    s.gallery.notice = true;
                                    cx.notify()
                                }),
                            )
                            .aria_label("Save changes")
                            .child("Save changes"),
                        )
                        .child(select(
                            t,
                            CHOICES[g.selected],
                            matches!(self.overlay, Some(Overlay::Select(_))),
                            cx.listener(|s, e: &ClickEvent, w, cx| {
                                s.open(Overlay::Select(e.position()), w, cx)
                            }),
                        ))
                        .child(
                            action(
                                t,
                                "palette",
                                cx.listener(|s, _, w, cx| s.open(Overlay::Palette, w, cx)),
                            )
                            .aria_label("Commands")
                            .child("Commands"),
                        )
                        .child(
                            button(
                                t,
                                "delete",
                                Variant::Destructive,
                                State::Enabled,
                                cx.listener(|s, _, w, cx| s.open(Overlay::Confirm, w, cx)),
                            )
                            .aria_label("Clear fields")
                            .child("Clear fields"),
                        )
                        .child(
                            button(
                                t,
                                "disabled",
                                Variant::Secondary,
                                State::Disabled,
                                |_, _, _| {},
                            )
                            .aria_label("Disabled")
                            .child("Disabled"),
                        )
                        .child(
                            button(
                                t,
                                "loading",
                                Variant::Secondary,
                                State::Loading {
                                    reduce_motion: cx.reduce_motion(),
                                },
                                |_, _, _| {},
                            )
                            .aria_label("Loading")
                            .child("Loading"),
                        ),
                ),
            )
            .child(
                section("Selection").child(
                    row()
                        .flex_wrap()
                        .child(choice(
                            t,
                            "Show labels",
                            Choice::Checkbox,
                            g.checked,
                            cx.listener(|s, _, _, cx| {
                                s.gallery.checked ^= true;
                                cx.notify()
                            }),
                        ))
                        .child(choice(
                            t,
                            "Automatic",
                            Choice::Radio,
                            !g.radio,
                            cx.listener(|s, _, _, cx| {
                                s.gallery.radio = false;
                                cx.notify()
                            }),
                        ))
                        .child(choice(
                            t,
                            "Manual",
                            Choice::Radio,
                            g.radio,
                            cx.listener(|s, _, _, cx| {
                                s.gallery.radio = true;
                                cx.notify()
                            }),
                        ))
                        .child(choice(
                            t,
                            "Enabled",
                            Choice::Switch,
                            g.enabled,
                            cx.listener(|s, _, _, cx| {
                                s.gallery.enabled ^= true;
                                cx.notify()
                            }),
                        ))
                        .child(choice(
                            t,
                            "Pin",
                            Choice::Toggle,
                            g.toggled,
                            cx.listener(|s, _, _, cx| {
                                s.gallery.toggled ^= true;
                                cx.notify()
                            }),
                        )),
                ),
            )
            .child(divider(t))
            .child(
                row()
                    .items_start()
                    .gap(LG)
                    .flex_wrap()
                    .child(
                        section("Display name")
                            .min_w(MENU)
                            .flex_1()
                            .child(g.fields[0].clone())
                            .when_else(
                                invalid,
                                |el| el.child(message(Icon::Error, t.error, "A name is required")),
                                |el| el.child(message(Icon::Check, t.success, "Valid name")),
                            ),
                    )
                    .child(
                        section("Notes")
                            .min_w(MENU)
                            .flex_1()
                            .child(g.fields[2].clone()),
                    ),
            )
            .child(
                section("Feedback").child(
                    row()
                        .flex_wrap()
                        .child(message(Icon::Check, t.success, "Complete"))
                        .child(badge(t, "Preview"))
                        .child(message(Icon::Warning, t.warning, "Unsaved changes"))
                        .child(spacer())
                        .child(div().w(MENU).child(progress(t, 0.67))),
                ),
            )
            .child(divider(t))
            .child(self.icons(t, cx))
    }
    fn icons(&self, t: Theme, cx: &App) -> Div {
        let field = &self.gallery.fields[1];
        let query = field.read(cx).value().to_lowercase();
        column()
            .child(
                row()
                    .child(header(t, "Iconography"))
                    .child(spacer())
                    .child(div().w(MENU).child(field.clone())),
            )
            .child(
                row().gap(XS).flex_wrap().children(
                    Icon::ALL
                        .iter()
                        .filter(|i| i.name().to_lowercase().contains(&query))
                        .map(|&icon| {
                            row()
                                .id(icon.name())
                                .size(CONTROL)
                                .justify_center()
                                .rounded(XS)
                                .hover(move |s| s.bg(t.hover))
                                .tooltip(tooltip(t, icon.name()))
                                .child(icon.draw(t.subtle))
                        }),
                ),
            )
    }
    fn tokens_page(&self, t: Theme, cx: &App) -> Div {
        let git = t.git;
        let swatches = |colors: Vec<(&'static str, Hsla)>| {
            row()
                .flex_wrap()
                .children(colors.into_iter().map(|(label, c)| {
                    column()
                        .gap(XS)
                        .w(SWATCH)
                        .child(
                            div()
                                .bg(c)
                                .h(LG)
                                .rounded(XS)
                                .border_1()
                                .border_color(t.divider),
                        )
                        .child(div().typeface(Type::Meta).child(label))
                }))
        };
        column()
            .gap(MD)
            .child(
                row().flex_wrap().children(
                    [
                        (Type::Title, "Title"),
                        (Type::Heading, "Heading"),
                        (Type::Body, "Body"),
                        (Type::Label, "Label"),
                        (Type::Meta, "Metadata"),
                        (Type::Code, "Mono"),
                    ]
                    .map(|(kind, label)| div().typeface(kind).child(label)),
                ),
            )
            .child(header(t, "Interface"))
            .child(swatches(vec![
                ("Canvas", t.background),
                ("Panel", t.panel),
                ("Surface", t.surface),
                ("Border", t.border),
                ("Focus", t.focus),
                ("Accent", t.accent),
            ]))
            .child(header(t, "Git semantics"))
            .child(swatches(vec![
                ("Added", git.added),
                ("Modified", git.modified),
                ("Deleted", git.deleted),
                ("Renamed", git.renamed),
                ("Copied", git.copied),
                ("Untracked", git.untracked),
                ("Ignored", git.ignored),
                ("Conflict", git.conflicted),
                ("Staged", git.staged),
                ("Unstaged", git.unstaged),
                ("Incoming", git.incoming),
                ("Outgoing", git.outgoing),
                ("Branch", git.branch),
                ("Added line", git.added_line),
                ("Removed line", git.removed_line),
                ("Inserted", git.inserted),
                ("Removed", git.removed),
            ]))
            .child(
                row()
                    .child(header(t, "Spacing"))
                    .children([XS, SM, MD, LG, XL].map(|v| {
                        row()
                            .child(div().size(v).bg(t.accent))
                            .child(format!("{}", f32::from(v)))
                    })),
            )
            .child(self.icons(t, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Session, Shell, Theme};
    use gpui::{TestAppContext, px, size};

    #[gpui::test]
    fn virtual_list_only_draws_visible_rows(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true);
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.simulate_resize(size(px(800.), px(460.)));
        cx.update(|_, cx| {
            shell.update(cx, |s, cx| {
                s.gallery.page = 2;
                cx.notify()
            })
        });
        cx.run_until_parked();
        let row = cx.debug_bounds("sample-1").unwrap();
        assert!(cx.debug_bounds("sample-9999").is_none());
        cx.simulate_click(row.center(), Default::default());
        cx.update(|_, cx| assert_eq!(shell.read(cx).gallery.record, 1));
    }
}
