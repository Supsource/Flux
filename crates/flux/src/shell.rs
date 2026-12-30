use crate::{commands::*, *};
use flux_core::WIDTHS;
use flux_ui::*;
use gpui::{prelude::*, *};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Overlay {
    Palette,
    Library(library::Panel),
    #[cfg(not(feature = "gallery"))]
    Stacks,
    #[cfg(not(feature = "gallery"))]
    Worktrees,
    #[cfg(not(feature = "gallery"))]
    Branches,
    #[cfg(not(feature = "gallery"))]
    Remotes,
    #[cfg(not(feature = "gallery"))]
    Accounts,
    Settings,
    Context(Point<Pixels>),
    #[cfg(feature = "gallery")]
    Select(Point<Pixels>),
    #[cfg(feature = "gallery")]
    Confirm,
}

pub struct Shell {
    #[cfg(not(feature = "gallery"))]
    pub(crate) history: crate::history::Panel,
    #[cfg(not(feature = "gallery"))]
    pub(crate) stacks: stacks::Panel,
    #[cfg(not(feature = "gallery"))]
    pub(crate) trees: crate::worktrees::Panel,
    #[cfg(not(feature = "gallery"))]
    pub(crate) branches: crate::branches::Panel,
    #[cfg(not(feature = "gallery"))]
    pub(crate) sync: crate::sync::Panel,
    #[cfg(not(feature = "gallery"))]
    pub(crate) accounts: crate::accounts::Panel,
    #[cfg(not(feature = "gallery"))]
    pub(crate) review: crate::review::Review,
    pub(crate) lib: library::Library,
    pub(crate) repo: repository::Workspace,
    root: FocusHandle,
    restore: Option<FocusHandle>,
    controls: [FocusHandle; 5],
    pub(crate) overlay: Option<Overlay>,
    query: Entity<Input>,
    pub(crate) index: usize,
    #[cfg(not(feature = "gallery"))]
    pub(crate) file_menu: bool,
    dragging: bool,
    #[cfg(feature = "gallery")]
    pub(crate) gallery: crate::gallery::Gallery,
}
impl Shell {
    pub fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |s, cx| {
                #[cfg(not(feature = "gallery"))]
                if s.history.warn_drafts(cx) {
                    s.lib.message =
                        Some("Unsaved merge drafts. Close again to discard them.".into());
                    cx.notify();
                    return false;
                }
                #[cfg(not(feature = "gallery"))]
                if s.review.writing()
                    || s.sync.busy()
                    || s.trees.writing
                    || s.stacks.writing
                    || s.branches.writing
                {
                    s.lib.message =
                        Some("Wait for the pending repository operation before closing.".into());
                    cx.notify();
                    return false;
                }
                if s.lib.busy() {
                    s.lib.cancel();
                    s.lib.message =
                        Some("Cancelling operation. Close again after it finishes.".into());
                    cx.notify();
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });
        let root = cx.focus_handle();
        w.focus(&root, cx);
        let query = cx.new(|cx| Input::new(Field::Search, "Search commands", cx));
        cx.subscribe(&query, |s, _, _: &Edited, cx| {
            s.index = 0;
            cx.notify()
        })
        .detach();
        cx.observe_window_activation(w, |s, w, cx| {
            if w.is_window_active() && s.repo.ready() {
                s.refresh(flux_git::Refresh::Full, cx)
            }
        })
        .detach();
        cx.on_release(|s, cx| {
            #[cfg(not(feature = "gallery"))]
            s.lib.flush_drafts(cx).detach();
            s.lib.cancel();
            #[cfg(not(feature = "gallery"))]
            s.review.suspend(cx);
            s.repo.stop(cx)
        })
        .detach();
        cx.on_app_quit(|s, cx| {
            #[cfg(not(feature = "gallery"))]
            s.accounts.stop();
            #[cfg(not(feature = "gallery"))]
            s.sync.stop();
            #[cfg(not(feature = "gallery"))]
            s.review.stop_writes();
            #[cfg(not(feature = "gallery"))]
            s.review.suspend(cx);
            s.repo.stop(cx);
            s.lib.cancel();
            #[cfg(not(feature = "gallery"))]
            let drafts = s.lib.flush_drafts(cx);
            let save = s.lib.flush(cx);
            async move {
                #[cfg(not(feature = "gallery"))]
                if !drafts.await {
                    tracing::warn!("draft flush failed");
                }
                if !save.await {
                    tracing::warn!("library flush failed");
                }
            }
        })
        .detach();
        Self {
            #[cfg(not(feature = "gallery"))]
            review: crate::review::Review::new(cx),
            repo: Default::default(),
            lib: library::Library::new(cx),
            #[cfg(not(feature = "gallery"))]
            accounts: crate::accounts::Panel::new(cx),
            #[cfg(not(feature = "gallery"))]
            history: crate::history::Panel::new(cx),
            #[cfg(not(feature = "gallery"))]
            stacks: stacks::Panel::new(cx),
            #[cfg(not(feature = "gallery"))]
            trees: crate::worktrees::Panel::new(cx),
            #[cfg(not(feature = "gallery"))]
            branches: crate::branches::Panel::new(cx),
            #[cfg(not(feature = "gallery"))]
            sync: crate::sync::Panel::new(cx),
            root,
            restore: None,
            controls: std::array::from_fn(|_| cx.focus_handle()),
            overlay: None,
            query,
            index: 0,
            #[cfg(not(feature = "gallery"))]
            file_menu: false,
            dragging: false,
            #[cfg(feature = "gallery")]
            gallery: crate::gallery::Gallery::new(cx),
        }
    }
    pub(crate) fn open(&mut self, overlay: Overlay, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(feature = "gallery"))]
        if self.trees.writing || self.stacks.writing {
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Stacks) {
            self.stacks.close(cx)
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Worktrees) {
            self.trees.close(cx)
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Branches) {
            self.branches.cancel()
        }
        if self.overlay.is_none() {
            self.restore = w.focused(cx)
        }
        #[cfg(not(feature = "gallery"))]
        {
            self.file_menu = false;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Accounts) {
            self.accounts.stop()
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Remotes) {
            self.sync.unreview(cx)
        }
        self.overlay = Some(overlay);
        self.index = 0;
        if overlay == Overlay::Palette {
            self.query.update(cx, |q, cx| q.clear(w, cx));
            w.focus(&self.query.focus_handle(cx), cx);
        } else {
            let initial = match overlay {
                Overlay::Settings => THEMES
                    .iter()
                    .position(|(a, _)| *a == cx.global::<Session>().preferences.appearance)
                    .unwrap_or_default(),
                #[cfg(feature = "gallery")]
                Overlay::Select(_) => self.gallery.selected,
                _ => 0,
            };
            w.focus(&self.controls[initial], cx);
        }
        cx.notify();
    }
    pub(crate) fn dismiss(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Accounts) {
            self.accounts.stop()
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Remotes) {
            self.sync.unreview(cx)
        }
        #[cfg(not(feature = "gallery"))]
        if self.trees.writing || self.stacks.writing {
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Stacks) {
            self.stacks.close(cx)
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Worktrees) {
            self.trees.close(cx)
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Branches) {
            self.branches.cancel()
        }
        if self.overlay.take().is_some() {
            w.focus(self.restore.take().as_ref().unwrap_or(&self.root), cx);
            cx.notify();
        }
    }
    pub(crate) fn execute(&mut self, cmd: Command, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(feature = "gallery"))]
        if self.trees.writing || self.stacks.writing {
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if let Command::WorktreeStep(back) = cmd {
            return self.worktrees(false, Some(worktrees::Origin::Step(back)), w, cx);
        }
        #[cfg(not(feature = "gallery"))]
        if cmd == Command::WorktreeCreate {
            return self.worktrees(false, Some(worktrees::Origin::Create), w, cx);
        }
        #[cfg(not(feature = "gallery"))]
        if let Command::Stacks(quick) = cmd {
            return self.stacks(quick, None, w, cx);
        }
        #[cfg(not(feature = "gallery"))]
        if let Command::Worktrees(quick) = cmd {
            return self.worktrees(quick, None, w, cx);
        }
        #[cfg(not(feature = "gallery"))]
        if let Command::Branch(a) = cmd {
            return self.branches(a, w, cx);
        }
        #[cfg(not(feature = "gallery"))]
        if let Command::Remote(a) = cmd {
            return self.remote_action(a, w, cx);
        }
        #[cfg(not(feature = "gallery"))]
        if cmd == Command::Accounts {
            return self.open_accounts(w, cx);
        }
        if cmd == Command::Settings {
            return self.open(Overlay::Settings, w, cx);
        }
        if !(self.overlay == Some(Overlay::Settings) && matches!(cmd, Command::Theme(_))) {
            self.dismiss(w, cx)
        }
        if self.library_command(cmd, w, cx) {
            return;
        }
        match cmd {
            #[cfg(not(feature = "gallery"))]
            Command::Resolve(a) => return self.resolve_action(a, w, cx),
            #[cfg(not(feature = "gallery"))]
            Command::Timeline(a) => return self.timeline(a, w, cx),
            #[cfg(not(feature = "gallery"))]
            Command::History => return self.toggle_history(w, cx),
            #[cfg(not(feature = "gallery"))]
            Command::Review(a) => return self.review_action(a, w, cx),
            Command::Open => return self.choose_repository(cx),
            Command::Refresh => return self.refresh(flux_git::Refresh::Full, cx),
            Command::Close => return self.close_repository(cx),
            _ => (),
        }
        if cmd == Command::Quit {
            #[cfg(not(feature = "gallery"))]
            if self.history.warn_drafts(cx) {
                self.lib.message = Some("Unsaved merge drafts. Quit again to discard them.".into());
                cx.notify();
                return;
            }
            #[cfg(not(feature = "gallery"))]
            if self.review.writing() || self.sync.busy() || self.branches.writing {
                self.lib.message =
                    Some("Wait for the pending repository operation before quitting.".into());
                cx.notify();
                return;
            }
            if self.lib.busy() {
                self.lib.cancel();
                self.lib.message = Some("Cancelling operation. Quit again when finished.".into());
                cx.notify();
                return;
            }
            return cx.quit();
        }
        let session = cx.global_mut::<Session>();
        cmd.apply(&mut session.preferences);
        session.changed = true;
        if matches!(cmd, Command::Theme(_)) {
            apply_theme(cx)
        }
        cx.notify();
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let shift = e.keystroke.modifiers.shift;
        #[cfg(not(feature = "gallery"))]
        if self.overlay.is_none() && key == "f1" {
            self.stacks(shift, None, w, cx);
            cx.stop_propagation();
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Stacks) && key != "escape" {
            if self.stack_key(key, shift, w, cx) {
                cx.stop_propagation();
                w.prevent_default()
            }
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay.is_none() && key == "f11" {
            self.worktrees(!shift, None, w, cx);
            cx.stop_propagation();
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Worktrees) && key != "escape" {
            if self.tree_key(key, shift, w, cx) {
                cx.stop_propagation();
                w.prevent_default()
            }
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay.is_none() && key == "f2" {
            self.branches(
                if shift {
                    branches::Action::Manage
                } else {
                    branches::Action::Quick
                },
                w,
                cx,
            );
            cx.stop_propagation();
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Branches) && key != "escape" {
            if self.branch_key(key, shift, w, cx) {
                cx.stop_propagation();
                w.prevent_default()
            }
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay.is_none() && key == "f4" {
            if shift {
                self.timeline(crate::history::Action::Conflicts, w, cx)
            } else {
                self.remote_action(crate::sync::Action::Manage, w, cx);
            }
            cx.stop_propagation();
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay.is_none()
            && (if key == "f3" && e.keystroke.modifiers.shift {
                self.timeline(crate::history::Action::Stashes, w, cx);
                true
            } else if key == "f3" {
                self.toggle_history(w, cx);
                true
            } else if self.history.active && !self.review.comparing() {
                let m = e.keystroke.modifiers;
                !m.platform && !m.control && !m.alt && self.history_key(key, w, cx)
            } else {
                if self.review_key(e, w, cx) {
                    true
                } else if self.history.active && self.review.comparing() && key == "escape" {
                    self.exit_delta(cx);
                    w.focus(&self.history.focus, cx);
                    true
                } else {
                    false
                }
            })
        {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if self.overlay == Some(Overlay::Accounts)
            && (self.delivery_key(key, w, cx)
                || self.collab_key(key, w, cx)
                || self.pull_key(key, w, cx))
        {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        #[cfg(not(feature = "gallery"))]
        if matches!(self.overlay, Some(Overlay::Accounts | Overlay::Remotes)) && key != "escape" {
            if key == "tab" {
                if shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
                if self.overlay == Some(Overlay::Remotes)
                    && !self.sync.focus.contains_focused(w, cx)
                {
                    w.focus(&self.sync.focus, cx);
                    w.focus_next(cx)
                }
                w.prevent_default();
                cx.stop_propagation()
            }
            return;
        }
        if key == "escape" && self.overlay.is_some() {
            self.dismiss(w, cx);
        } else if let Some(Overlay::Library(panel)) = self.overlay {
            if !self.library_key(panel, key, shift, w, cx) {
                return;
            }
        } else if key == "f10" && shift {
            self.open(Overlay::Context(w.mouse_position()), w, cx)
        } else if let Some(overlay) = self.overlay {
            let reverse = matches!(key, "up" | "left") || key == "tab" && shift;
            if overlay == Overlay::Palette || matches!(overlay, Overlay::Context(_)) {
                let count = if overlay == Overlay::Palette {
                    self.available(self.query.read(cx).value()).count()
                } else {
                    2
                };
                match key {
                    "up" | "down" | "tab" => self.index = cycle(self.index, count, reverse),
                    "enter" | "space" if key == "enter" || overlay != Overlay::Palette => {
                        let cmd = if overlay == Overlay::Palette {
                            self.available(self.query.read(cx).value())
                                .nth(self.index)
                                .map(|e| e.command)
                        } else {
                            self.menu_entries("", true)
                                .nth(self.index)
                                .map(|e| e.command)
                        };
                        if let Some(cmd) = cmd {
                            self.execute(cmd, w, cx)
                        }
                    }
                    _ => return,
                }
            } else if matches!(key, "tab" | "left" | "right" | "up" | "down") {
                let count = match overlay {
                    Overlay::Settings => {
                        if key == "tab" {
                            5
                        } else {
                            3
                        }
                    }
                    #[cfg(feature = "gallery")]
                    Overlay::Select(_) => 3,
                    _ => 2,
                };
                let current = self
                    .controls
                    .iter()
                    .position(|h| h.is_focused(w))
                    .unwrap_or(0);
                let next = cycle(current, count, reverse);
                w.focus(&self.controls[next], cx);
                if overlay == Overlay::Settings && key != "tab" {
                    self.execute(Command::Theme(THEMES[next].0), w, cx)
                }
            } else {
                return;
            }
        } else if key == "enter" && self.sidebar_enter(w, cx) {
            cx.notify()
        } else if key == "tab" {
            if shift {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify()
    }

    fn appearance(&self, t: Theme, p: Preferences, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = dialog(t, "Appearance");
        #[cfg(not(feature = "gallery"))]
        let panel = panel
            .when(self.repo.current.is_some(), |panel| {
                panel.child(
                    action(
                        t,
                        "repository-remotes",
                        cx.listener(|s, _, w, cx| {
                            s.remote_action(crate::sync::Action::Manage, w, cx)
                        }),
                    )
                    .child(Icon::Fetch.draw(t.subtle))
                    .child("Repository remotes…"),
                )
            })
            .child(
                action(
                    t,
                    "accounts",
                    cx.listener(|s, _, w, cx| s.open_accounts(w, cx)),
                )
                .child(Icon::Account.draw(t.subtle))
                .child("GitHub accounts…"),
            );
        panel
            .child(div().typeface(Type::Heading).child("Appearance"))
            .child(
                column()
                    .child(header(t, "Color theme"))
                    .child(segments(t).children(THEMES.iter().enumerate().map(
                        |(i, &(a, icon))| {
                            segment(
                                t,
                                a.label(),
                                a == p.appearance,
                                cx.listener(move |s, _, w, cx| s.execute(Command::Theme(a), w, cx)),
                            )
                            .track_focus(&self.controls[i])
                            .flex_1()
                            .child(icon.draw(t.subtle))
                            .child(a.label())
                        },
                    )))
                    .child(
                        div()
                            .typeface(Type::Meta)
                            .text_color(t.muted)
                            .child("System follows your computer’s appearance."),
                    ),
            )
            .child(divider(t))
            .child(
                row()
                    .child(
                        action(
                            t,
                            "defaults",
                            cx.listener(|_, _, _, cx| {
                                let session = cx.global_mut::<Session>();
                                session.preferences = Preferences::default();
                                session.changed = true;
                                apply_theme(cx);
                                cx.notify()
                            }),
                        )
                        .track_focus(&self.controls[3])
                        .aria_label("Reset theme and layout")
                        .child("Reset theme and layout"),
                    )
                    .child(spacer())
                    .child(
                        button(
                            t,
                            "done",
                            Variant::Primary,
                            State::Enabled,
                            cx.listener(|s, _, w, cx| s.dismiss(w, cx)),
                        )
                        .track_focus(&self.controls[4])
                        .aria_label("Done")
                        .child("Done"),
                    ),
            )
    }
    fn available<'a>(&'a self, q: &'a str) -> impl Iterator<Item = &'static Entry> + 'a {
        search(q, self.repo.active()).filter(|e| match e.command {
            #[cfg(not(feature = "gallery"))]
            Command::Stacks(_) => self.repo.current.is_some() && !self.stacks.writing,
            #[cfg(not(feature = "gallery"))]
            Command::WorktreeCreate | Command::WorktreeStep(_) | Command::Worktrees(_) => {
                self.repo.current.is_some() && !self.trees.writing
            }
            #[cfg(not(feature = "gallery"))]
            Command::Branch(_) => self.repo.current.is_some() && !self.branches.writing,
            #[cfg(not(feature = "gallery"))]
            Command::Remote(a) => self.remote_available(a),
            #[cfg(not(feature = "gallery"))]
            Command::Resolve(a) => self.resolve_available(a),
            #[cfg(not(feature = "gallery"))]
            Command::Timeline(a) => self.timeline_available(a),
            #[cfg(not(feature = "gallery"))]
            Command::History => self.repo.current.is_some(),
            #[cfg(not(feature = "gallery"))]
            Command::Review(a) => {
                (!self.history.active || self.review.comparing()) && self.review.available(a)
            }
            Command::Next | Command::Previous => self.lib.data.tabs.len() > 1,
            Command::Reopen => self.lib.closed.is_some(),
            Command::Favorite | Command::Reveal | Command::Manage | Command::Remove => {
                self.lib.data.active.is_some()
            }
            Command::Create | Command::CloneRepo => !self.lib.busy(),
            _ => true,
        })
    }
    fn menu_entries<'a>(
        &'a self,
        q: &'a str,
        context: bool,
    ) -> impl Iterator<Item = &'static Entry> + 'a {
        self.available(q).filter(move |entry| {
            #[cfg(not(feature = "gallery"))]
            if context && self.file_menu {
                use crate::review::{Action, Write};
                return matches!(
                    entry.command,
                    Command::Review(Action::Mutate(Write::Stage | Write::Unstage))
                );
            }
            !context || COMMANDS[..2].iter().any(|e| e.command == entry.command)
        })
    }
    fn options(&self, t: Theme, context: bool, cx: &mut Context<Self>) -> Div {
        let q = if context {
            ""
        } else {
            self.query.read(cx).value()
        };
        let mut list = column().gap_0();
        let mut found = false;
        for (i, e) in self
            .menu_entries(q, context)
            .enumerate()
            .skip(if context {
                0
            } else {
                self.index.saturating_sub(8)
            })
            .take(if context { 2 } else { 10 })
        {
            found = true;
            list = list.child(
                item(
                    t,
                    e.name,
                    i == self.index,
                    cx.listener(move |s, _, w, cx| s.execute(e.command, w, cx)),
                )
                .h(XL)
                .aria_label(e.name)
                .role(if context {
                    Role::MenuItem
                } else {
                    Role::ListBoxOption
                })
                .tab_stop(false)
                .child(e.icon.draw(t.subtle))
                .child(e.name)
                .child(spacer())
                .when(!e.hint.is_empty(), |el| el.child(shortcut(t, e.hint))),
            );
        }
        list.when(!found, |el| {
            el.child(
                div()
                    .p(LG)
                    .text_color(t.muted)
                    .child("No matching commands"),
            )
        })
    }
    fn layer(&self, overlay: Overlay, t: Theme, p: Preferences, cx: &mut Context<Self>) -> Div {
        let layer = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| s.dismiss(w, cx)),
            );
        let stop = |_: &MouseDownEvent, _: &mut Window, cx: &mut App| cx.stop_propagation();
        match overlay {
            #[cfg(not(feature = "gallery"))]
            Overlay::Stacks => layer.bg(t.overlay).child(
                self.stack_view(t, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
            #[cfg(not(feature = "gallery"))]
            Overlay::Worktrees => layer.bg(t.overlay).child(
                self.tree_dialog(t, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
            #[cfg(not(feature = "gallery"))]
            Overlay::Branches => layer.bg(t.overlay).child(
                self.branch_dialog(t, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
            #[cfg(not(feature = "gallery"))]
            Overlay::Remotes => layer.bg(t.overlay).child(
                self.remote_dialog(t, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
            #[cfg(not(feature = "gallery"))]
            Overlay::Accounts => layer.bg(t.overlay).child(
                self.account_dialog(t, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
            Overlay::Library(panel) => layer.bg(t.overlay).child(
                self.library_dialog(panel, t, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
            Overlay::Palette => layer.bg(t.overlay).child(
                dialog(t, "Command palette")
                    .gap(SM)
                    .p(SM)
                    .on_mouse_down(MouseButton::Left, stop)
                    .child(self.query.clone())
                    .max_h(relative(0.9))
                    .overflow_y_scroll()
                    .child(self.options(t, false, cx))
                    .child(divider(t))
                    .child(
                        div()
                            .typeface(Type::Meta)
                            .text_color(t.muted)
                            .px(SM)
                            .child("↑ ↓   Navigate       ↵   Run       Esc   Dismiss"),
                    ),
            ),
            Overlay::Settings => layer.bg(t.overlay).child(
                div()
                    .on_mouse_down(MouseButton::Left, stop)
                    .child(self.appearance(t, p, cx)),
            ),
            Overlay::Context(at) => layer.child(menu(
                t,
                at,
                div()
                    .w(MENU)
                    .track_focus(&self.controls[0])
                    .on_mouse_down(MouseButton::Left, stop)
                    .child(self.options(t, true, cx)),
            )),
            #[cfg(feature = "gallery")]
            Overlay::Select(at) => layer.child(menu(
                t,
                at,
                self.dropdown(t, &self.controls, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            )),
            #[cfg(feature = "gallery")]
            Overlay::Confirm => layer.bg(t.overlay).child(
                self.confirm(t, &self.controls, cx)
                    .on_mouse_down(MouseButton::Left, stop),
            ),
        }
    }

    #[cfg(not(feature = "gallery"))]
    fn welcome(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        column()
            .items_center()
            .justify_center()
            .flex_1()
            .gap(XL)
            .child(Icon::Flux.draw(t.accent).size(MARK))
            .child(empty(
                t,
                if self.lib.data.entries.is_empty() {
                    "Welcome to Flux"
                } else {
                    "Select a repository"
                },
                "Open, create or clone a Git repository.",
            ))
            .child(
                column()
                    .w(QUICK)
                    .child(
                        button(
                            t,
                            "open-repository",
                            Variant::Primary,
                            State::Enabled,
                            cx.listener(|s, _, _, cx| s.choose_repository(cx)),
                        )
                        .aria_label("Open repository")
                        .child(Icon::Folder.draw(t.on_accent))
                        .child("Open repository"),
                    )
                    .gap(XS)
                    .children(
                        [
                            Command::CloneRepo,
                            Command::Create,
                            Command::Path,
                            Command::Switch,
                        ]
                        .into_iter()
                        .filter(|cmd| *cmd != Command::Switch || !self.lib.data.entries.is_empty())
                        .map(|cmd| self.command_row(cmd, t, cx)),
                    ),
            )
    }
    fn workspace(&self, t: Theme, p: Preferences, w: &Window, cx: &mut Context<Self>) -> Div {
        let width = px(p.sidebar_width.into()).min(w.viewport_size().width - MIN_CONTENT);
        let mut center =
            row()
                .items_stretch()
                .gap_0()
                .min_h_0()
                .flex_1()
                .when(!p.sidebar_hidden, |el| {
                    el.child(
                        div()
                            .relative()
                            .flex_none()
                            .w(width)
                            .bg(t.panel)
                            .border_r_1()
                            .border_color(t.divider)
                            .child({
                                #[cfg(feature = "gallery")]
                                {
                                    self.navigation(t, cx)
                                }
                                #[cfg(not(feature = "gallery"))]
                                {
                                    self.sidebar(t, cx)
                                }
                            })
                            .child(split_handle(t).on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|s, _, _, _| s.dragging = true),
                            )),
                    )
                });
        #[cfg(feature = "gallery")]
        {
            center = center.child(self.showcase(t, cx));
        }
        #[cfg(not(feature = "gallery"))]
        {
            center = center.child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap_0()
                    .child(self.tab_strip(t, cx))
                    .child(if self.repo.active() || self.repo.failed() {
                        self.repository_view(t, cx)
                    } else {
                        self.welcome(t, cx)
                    }),
            );
        }
        center
    }
}
impl Render for Shell {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let p = cx.global::<Session>().preferences;
        #[cfg(not(feature = "gallery"))]
        self.review_size(
            f32::from(w.viewport_size().width)
                - if p.sidebar_hidden {
                    0.
                } else {
                    f32::from(px(p.sidebar_width.into()).min(w.viewport_size().width - MIN_CONTENT))
                },
            cx,
        );
        let theme = if t.dark { "Flux Dark" } else { "Flux Light" };
        let title = if cfg!(feature = "gallery") {
            "Component gallery"
        } else {
            "Flux"
        };
        let bar = toolbar(t)
            .child(Icon::Flux.draw(t.accent).size(LINE))
            .child(div().typeface(Type::Heading).child(title))
            .child(icon_button(
                t,
                Icon::Panel,
                "Toggle sidebar",
                cx.listener(|s, _, w, cx| s.execute(Command::Toggle, w, cx)),
            ))
            .child(spacer())
            .child(
                button(
                    t,
                    "commands",
                    Variant::Secondary,
                    State::Enabled,
                    cx.listener(|s, _, w, cx| s.open(Overlay::Palette, w, cx)),
                )
                .w(MENU)
                .text_color(t.muted)
                .child(Icon::Search.draw(t.subtle))
                .aria_label("Search commands")
                .child("Search commands")
                .child(spacer())
                .child(shortcut(t, PALETTE)),
            )
            .child(spacer())
            .child(icon_button(
                t,
                Icon::Settings,
                "Appearance settings",
                cx.listener(|s, _, w, cx| s.open(Overlay::Settings, w, cx)),
            ));
        let status = status_bar(t)
            .child(Icon::Panel.draw(t.subtle))
            .child(if p.sidebar_hidden {
                "Sidebar hidden"
            } else {
                "Sidebar visible"
            })
            .child(spacer())
            .child(if t.dark { Icon::Dark } else { Icon::Light }.draw(t.subtle))
            .child(theme);
        column()
            .relative()
            .gap_0()
            .size_full()
            .bg(t.background)
            .text_color(t.text)
            .typeface(Type::Body)
            .track_focus(&self.root)
            .on_key_down(cx.listener(Self::key))
            .on_action(cx.listener(|s, _: &CreateAction, w, cx| s.execute(Command::Create, w, cx)))
            .on_action(
                cx.listener(|s, _: &CloneRepoAction, w, cx| s.execute(Command::CloneRepo, w, cx)),
            )
            .on_action(cx.listener(|s, _: &SwitchAction, w, cx| s.execute(Command::Switch, w, cx)))
            .on_action(cx.listener(|s, _: &NextAction, w, cx| s.execute(Command::Next, w, cx)))
            .on_action(
                cx.listener(|s, _: &PreviousAction, w, cx| s.execute(Command::Previous, w, cx)),
            )
            .on_action(cx.listener(|s, _: &ReopenAction, w, cx| s.execute(Command::Reopen, w, cx)))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| {
                if !cfg!(feature = "gallery") {
                    s.open_many(paths.0.to_vec(), cx)
                }
            }))
            .on_action(cx.listener(|s, _: &Quit, w, cx| {
                cx.stop_propagation();
                s.execute(Command::Quit, w, cx)
            }))
            .on_action(cx.listener(|s, _: &OpenRepo, w, cx| s.execute(Command::Open, w, cx)))
            .on_action(cx.listener(|_s, _: &crate::InspectHistory, _w, _cx| {
                #[cfg(not(feature = "gallery"))]
                _s.timeline(crate::history::Action::Investigate, _w, _cx)
            }))
            .on_action(cx.listener(|_s, _: &crate::OpenBisect, _w, _cx| {
                #[cfg(not(feature = "gallery"))]
                _s.timeline(crate::history::Action::Bisect, _w, _cx)
            }))
            .on_action(cx.listener(|_s, _: &ToggleHistory, _w, _cx| {
                #[cfg(not(feature = "gallery"))]
                _s.execute(Command::History, _w, _cx);
            }))
            .on_action(cx.listener(|_s, _: &ManageStacks, _w, _cx| {
                #[cfg(not(feature = "gallery"))]
                _s.execute(Command::Stacks(false), _w, _cx)
            }))
            .on_action(cx.listener(|_s, _: &ManageWorktrees, _w, _cx| {
                #[cfg(not(feature = "gallery"))]
                _s.execute(Command::Worktrees(false), _w, _cx)
            }))
            .on_action(cx.listener(|_s, _: &ManageBranches, _w, _cx| {
                #[cfg(not(feature = "gallery"))]
                _s.branches(crate::branches::Action::Manage, _w, _cx);
            }))
            .on_action(cx.listener(|s, _: &RefreshRepo, w, cx| s.execute(Command::Refresh, w, cx)))
            .on_action(cx.listener(|s, _: &CloseRepo, w, cx| s.execute(Command::Close, w, cx)))
            .on_action(cx.listener(|s, _: &ToggleSidebar, w, cx| s.execute(Command::Toggle, w, cx)))
            .on_action(cx.listener(|s, _: &OpenPalette, w, cx| s.open(Overlay::Palette, w, cx)))
            .on_action(cx.listener(|s, _: &OpenSettings, w, cx| s.open(Overlay::Settings, w, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    if s.overlay.is_none() {
                        s.open(Overlay::Context(e.position), w, cx)
                    }
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if s.dragging && e.dragging() {
                    let session = cx.global_mut::<Session>();
                    let x = f32::from(e.position.x.min(w.viewport_size().width - MIN_CONTENT))
                        .round() as u16;
                    session.preferences.sidebar_width = x.clamp(*WIDTHS.start(), *WIDTHS.end());
                    session.changed = true;
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.dragging = false),
            )
            .child(bar)
            .child(self.workspace(t, p, w, cx))
            .when(!cfg!(feature = "gallery"), |el| {
                el.child(self.notice(t, cx))
            })
            .child(status)
            .when_some(self.overlay, |el, overlay| {
                el.child(self.layer(overlay, t, p, cx))
            })
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::{Appearance, OpenPalette, OpenSettings, Overlay, Session, Shell, Theme};
    use gpui::{Focusable, TestAppContext, px, size};

    fn setup(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true);
        });
    }

    #[gpui::test]
    fn palette_keyboard_and_focus(cx: &mut TestAppContext) {
        setup(cx);
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.dispatch_action(OpenPalette);
        cx.simulate_input("dark");
        cx.update(|w, cx| {
            let s = shell.read(cx);
            assert!(s.query.focus_handle(cx).is_focused(w));
            assert_eq!(s.query.read(cx).value(), "dark");
        });
        cx.simulate_keystrokes("enter");
        cx.update(|w, cx| {
            assert!(shell.read(cx).root.is_focused(w));
            assert!(cx.global::<Theme>().dark);
            assert_eq!(
                cx.global::<Session>().preferences.appearance,
                Appearance::Dark
            );
        });
        cx.dispatch_action(OpenSettings);
        cx.simulate_keystrokes("left");
        cx.update(|_, cx| assert!(!cx.global::<Theme>().dark));
        cx.simulate_keystrokes("tab shift-tab escape");
        cx.update(|w, cx| assert!(shell.read(cx).root.is_focused(w)));
        cx.simulate_resize(size(px(600.), px(360.)));
        cx.dispatch_action(OpenPalette);
        cx.simulate_input("unknown");
        cx.simulate_keystrokes("down enter");
        cx.update(|_, cx| assert!(shell.read(cx).overlay == Some(Overlay::Palette)));
    }

    #[cfg(feature = "gallery")]
    #[gpui::test]
    fn confirmation_and_fields(cx: &mut TestAppContext) {
        setup(cx);
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.update(|w, cx| {
            w.focus(&shell.read(cx).gallery.fields[2].focus_handle(cx), cx);
        });
        cx.simulate_input("first");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("second");
        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a cmd-c right cmd-v"
        } else {
            "ctrl-a ctrl-c right ctrl-v"
        });
        cx.update(|w, cx| {
            assert_eq!(
                shell.read(cx).gallery.fields[2].read(cx).value(),
                "first\nsecondfirst\nsecond"
            );
            shell.update(cx, |s, cx| s.open(Overlay::Confirm, w, cx))
        });
        cx.simulate_keystrokes("escape");
        cx.update(|w, cx| {
            assert!(
                shell.read(cx).gallery.fields[2]
                    .focus_handle(cx)
                    .is_focused(w)
            );
            shell.update(cx, |s, cx| s.open(Overlay::Confirm, w, cx))
        });
        cx.simulate_keystrokes("tab");
        cx.update(|w, cx| assert!(shell.read(cx).controls[1].is_focused(w)));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        cx.update(|_, cx| assert!(shell.read(cx).gallery.fields[2].read(cx).value().is_empty()));
    }

    #[gpui::test]
    fn tooltip_hover(cx: &mut TestAppContext) {
        setup(cx);
        let executor = cx.executor();
        let (_, cx) = cx.add_window_view(Shell::new);
        let button = cx.debug_bounds("Toggle sidebar").unwrap();
        cx.simulate_mouse_move(button.center(), None, Default::default());
        cx.run_until_parked();
        executor.advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert!(cx.debug_bounds("flux-tooltip").is_some());
        cx.simulate_mouse_move(gpui::point(px(10.), px(240.)), None, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("flux-tooltip").is_none());
    }
}
