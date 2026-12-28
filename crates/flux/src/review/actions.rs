//! Shortcuts, clipboard operations and explicit external actions.
use super::Action;
use super::*;
impl Shell {
    pub fn review_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let r = &mut self.review;
        if r.active.is_none() {
            return false;
        }
        let m = e.keystroke.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let focused = |i: &Option<Entity<Input>>| {
            i.as_ref().is_some_and(|v| v.focus_handle(cx).is_focused(w))
        };
        let key = e.keystroke.key.as_str();
        let a = match key {
            "escape" if r.writes.has_dialog() => Mutate(Write::Dismiss),
            "f12" if r.writes.confirming() && r.confirmation.is_focused(w) && !e.is_held => {
                Mutate(Write::Confirm)
            }
            "f9" => Mutate(Write::Compose),
            "enter" if cmd && r.tab.composing => Mutate(Write::Submit),
            "escape" if r.tab.composing => Mutate(Write::CloseComposer),
            "f5" => Mutate(match (r.tab.mode, m.shift) {
                (Comparison::Staged, true) => Write::UnstageLines,
                (Comparison::Staged, false) => Write::UnstageHunk,
                (_, true) => Write::StageLines,
                _ => Write::StageHunk,
            }),
            "f6" => Mutate(if m.shift {
                Write::Unstage
            } else {
                Write::Stage
            }),
            "f" if cmd => {
                if m.shift {
                    Filter
                } else {
                    Find
                }
            }
            "g" if cmd && r.tab.search => Match(m.shift),
            "f7" => {
                if m.shift {
                    Back
                } else {
                    Forward
                }
            }
            "f8" => {
                if m.shift {
                    Prev
                } else {
                    Next
                }
            }
            "escape" if r.groups => Group,
            "escape" if r.options => Options,
            "escape" if r.tab.search => Find,
            "escape" if focused(&r.tab.filter) => Files,
            "enter" if focused(&r.tab.find) => Match(m.shift),
            "enter" if focused(&r.tab.filter) => Viewer,
            "up" | "down" if r.list.is_focused(w) || focused(&r.tab.filter) => {
                if key == "up" {
                    Prev
                } else {
                    Next
                }
            }
            "c" if cmd && r.focus.is_focused(w) => {
                if let Some((side, a, b)) = r.selection
                    && let Some(t) = r.cache.doc.as_ref().and_then(|d| d.text())
                    && a != b
                {
                    copy(t.sources[side].text[a.min(b)..a.max(b)].to_owned(), cx);
                    return true;
                }
                return false;
            }
            "left" | "right" if r.focus.is_focused(w) => {
                r.pan(
                    if key == "left" { -64. } else { 64. },
                    self.lib.data.review,
                    cx,
                );
                return true;
            }
            "up" | "down" | "pageup" | "pagedown" | "home" | "end" if r.focus.is_focused(w) => {
                let i = r.tab.scroll.0.borrow().base_handle.logical_scroll_top().0;
                let max = r
                    .cache
                    .layout
                    .as_ref()
                    .map_or(0, |l| l.rows.len().saturating_sub(1));
                let dest = match key {
                    "up" => i.saturating_sub(1),
                    "down" => i + 1,
                    "pageup" => i.saturating_sub(16),
                    "pagedown" => i + 16,
                    "home" => 0,
                    _ => max,
                };
                r.tab
                    .scroll
                    .scroll_to_item_strict(dest.min(max), ScrollStrategy::Top);
                cx.notify();
                return true;
            }
            _ => return false,
        };
        if !r.available(a) {
            return false;
        }
        self.review_action(a, w, cx);
        true
    }
    pub fn review_action(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let r = &mut self.review;
        let tab = &mut r.tab;
        let p = &mut self.lib.data.review;
        match a {
            Mutate(op) => return self.write_action(op, w, cx),
            Options => {
                r.options = !r.options;
                return;
            }
            Zoom => {
                r.zoom = (r.zoom + 1) % 4;
                return;
            }
            Files | Filter => {
                if r.width < REVIEW_MIN + 160. {
                    tab.browsing = true;
                }
                if a == Filter {
                    if let Some(f) = &r.tab.filter {
                        w.focus(&f.focus_handle(cx), cx)
                    }
                } else {
                    w.focus(&r.list, cx)
                }
                return;
            }
            Viewer => {
                tab.composing = false;
                tab.browsing = false;
                w.focus(&r.focus, cx);
                return;
            }
            Tree => {
                tab.tree = !tab.tree;
                return self.rebuild(cx);
            }
            Group => {
                r.groups = !r.groups;
                return;
            }
            Choose(g) => {
                r.groups = false;
                tab.group = g;
                tab.mode = match tab.group {
                    1 => Comparison::Staged,
                    2 => Comparison::Unstaged,
                    _ => Comparison::Combined,
                };
                r.clear(cx);
                return self.rebuild(cx);
            }
            Ignored => {
                r.ignored = !r.ignored;
                for saved in r.tabs.values_mut() {
                    if saved.group == 5 {
                        saved.group = 0
                    }
                }
                if tab.group == 5 {
                    tab.group = 0
                }
                return self.refresh(Refresh::Files, cx);
            }
            Next | Prev => {
                let Some((_, snap)) = &self.repo.current else {
                    return;
                };
                let Some(files) = snap.status.as_ref().and_then(|s| s.files.as_ref()) else {
                    return;
                };
                let n = r.files.len();
                if n == 0 {
                    return;
                }
                let i = r
                    .files
                    .iter()
                    .position(|&j| Some(&files[j].path) == tab.path.as_ref())
                    .unwrap_or(0);
                let dest = r.files[(i + if a == Prev { n - 1 } else { 1 }) % n];
                let mut changed = false;
                if tab.tree {
                    for dir in files[dest].path.ancestors() {
                        changed |= tab.closed.remove(dir);
                    }
                }
                tab.browsing = false;
                self.select_file(Some(dest), cx);
                if changed {
                    self.rebuild(cx)
                }
                if let Some(i) = self
                    .review
                    .nodes
                    .iter()
                    .position(|v| matches!(v,Node::File(j)if *j==dest))
                {
                    self.review
                        .tab
                        .nav
                        .scroll_to_item(i, ScrollStrategy::Nearest)
                }
                return;
            }
            Forward | Back | Match(_) => {
                let Some(l) = &r.cache.layout else { return };
                let search = matches!(a, Match(_));
                let (i, n) = if search {
                    (&mut r.hit, l.hits.len())
                } else {
                    (&mut r.hunk, l.hunks.len())
                };
                if n > 0 {
                    *i =
                        (*i + if matches!(a, Back | Match(true)) {
                            n - 1
                        } else {
                            1
                        }) % n;
                    tab.scroll.scroll_to_item_strict(
                        if search { l.hits[*i].row } else { l.hunks[*i] },
                        ScrollStrategy::Center,
                    )
                }
                return;
            }
            Relative | Absolute | Edit | Reveal => {
                let Some(path) = tab.path.clone() else { return };
                let Some((_, snap)) = &self.repo.current else {
                    return;
                };
                let root = snap.location.root.clone();
                if matches!(a, Relative | Absolute) {
                    let path = if a == Relative { path } else { root.join(path) };
                    if let Ok(s) = path.into_os_string().into_string() {
                        copy(s, cx)
                    } else {
                        self.lib.message = Some("Path cannot be represented as Unicode".into())
                    }
                    return;
                }
                let task = cx.background_spawn(async move {
                    let path = diff::working_file(&root, &path).ok()?;
                    if a == Edit {
                        open_editor(&path)?
                    }
                    Some(path)
                });
                cx.spawn(async move |weak, cx| {
                    let result = task.await;
                    let _ = weak.update(cx, |s, cx| match result {
                        Some(p) => {
                            if a == Reveal {
                                cx.reveal_path(&p)
                            }
                        }
                        None => {
                            s.lib.message = Some("File or system text editor unavailable".into());
                            cx.notify()
                        }
                    });
                })
                .detach();
                return;
            }
            Ref => {
                if let Some((side, _, pos)) = r.selection
                    && let Some(doc) = &r.cache.doc
                    && let Some(t) = doc.text()
                {
                    let line = t.sources[side].line_number(pos);
                    copy(
                        format!(
                            "{:?} {}:{line}",
                            doc.result.files[side].endpoint,
                            doc.result.files[side].path.display()
                        ),
                        cx,
                    )
                }
                return;
            }
            Copy | Hunk => {
                let Some(doc) = r.cache.doc.clone() else {
                    return;
                };
                let gaps = r.gaps.clone();
                let context = if r.full { usize::MAX } else { p.context() };
                let h = (a == Hunk).then_some(r.hunk);
                let task =
                    cx.background_spawn(
                        async move { doc.text().map(|t| export(t, context, &gaps, h)) },
                    );
                let epoch = r.epoch;
                cx.spawn(async move |weak, cx| {
                    if let Some(text) = task.await {
                        let _ = weak.update(cx, |s, cx| {
                            if s.review.epoch == epoch {
                                copy(text, cx)
                            }
                        });
                    }
                })
                .detach();
                return;
            }
            Find => {
                tab.composing = false;
                tab.search = !tab.search;
                if tab.search
                    && let Some(i) = &tab.find
                {
                    w.focus(&i.focus_handle(cx), cx)
                } else {
                    w.focus(&r.focus, cx)
                }
            }
            Case => tab.exact = !tab.exact,
            Compare(mode) => {
                tab.mode = mode;
                tab.scroll = Default::default();
                r.gaps.clear();
                r.full = false
            }
            Gap(start) => {
                r.gaps.insert(start);
            }
            Expand => r.full = true,
            Collapse => {
                r.full = false;
                r.gaps.clear()
            }
            _ => {
                match a {
                    Mode => p.split = !p.split,
                    Space => p.spaces = !p.spaces,
                    Ignore => p.ignore = !p.ignore,
                    Wrap => {
                        p.wrap = !p.wrap;
                        r.x = 0.
                    }
                    Syntax => p.plain = !p.plain,
                    Inline => p.no_inline = !p.no_inline,
                    Font => p.font_index = (p.font_index % 5 + 1) % 5,
                    Lines => {
                        r.full = false;
                        r.gaps.clear();
                        p.context_index = (p.context_index % 4 + 1) % 4
                    }
                    _ => return,
                }
                self.persist(cx)
            }
        }
        self.schedule(cx)
    }
}
pub(super) fn copy(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text))
}
fn open_editor(path: &Path) -> Option<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        cmd.args(["-a", "TextEdit"]);
        cmd
    };
    #[cfg(windows)]
    let mut cmd = std::process::Command::new(r"C:\Windows\System32\notepad.exe");
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut cmd = std::process::Command::new(
        [
            "/usr/bin/gedit",
            "/usr/bin/kate",
            "/usr/bin/gnome-text-editor",
        ]
        .into_iter()
        .find(|p| Path::new(p).is_file())?,
    );
    cmd.arg(path).status().ok()?.success().then_some(())
}
