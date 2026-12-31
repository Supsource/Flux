use super::*;
use flux_git::{
    advanced::{Checkpoint, Instruction, Rebase},
    conflict::Choice,
    mutation::Failure,
};
pub(super) struct Planner {
    cat: Arc<Catalog>,
    plan: Rebase,
    selected: usize,
    onto: Entity<Input>,
    message: Entity<Input>,
    stop: Option<Preview>,
    pub(super) saved: Option<Checkpoint>,
    notice: String,
    dependents: Option<String>,
    confirmation: Option<Change>,
}
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Select(usize),
    Move(bool),
    Set(Instruction),
    Auto,
    Review,
    Continue,
    Skip,
    Take(ChoiceKey),
    Save,
    Discard,
    Back,
}
#[derive(Clone, Copy, PartialEq)]
enum ChoiceKey {
    Left,
    Right,
    Both,
}
pub(super) fn directory(cat: &Catalog) -> Result<PathBuf, Issue> {
    if cfg!(test) {
        return Ok(cat
            .snapshot()
            .location
            .root
            .parent()
            .ok_or(Failure::Recovery)?
            .join("test-rebase"));
    }
    Ok(flux_core::Storage::discover()
        .map_err(|_| Failure::Recovery)?
        .recovery_dir()
        .with_file_name("rebase-v1"))
}
impl Planner {
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        if let Some(p) = self.stop.as_ref().and_then(Preview::pause) {
            self.message.read(cx).value()
                != self
                    .saved
                    .as_ref()
                    .and_then(|s| s.draft(p))
                    .unwrap_or(&p.result)
        } else {
            self.plan.rows[self.selected].action == Instruction::Reword
                && self.message.read(cx).value() != self.plan.rows[self.selected].message
        }
    }
    fn capture(&mut self, cx: &App) {
        self.plan.onto = self.onto.read(cx).value().trim().to_owned();
        if self.stop.is_none() && self.plan.rows[self.selected].action == Instruction::Reword {
            self.plan.rows[self.selected].message = self.message.read(cx).value().into()
        }
    }
    fn bind(&mut self, cx: &mut Context<Shell>) {
        let value = if let Some(p) = self.stop.as_ref().and_then(Preview::pause) {
            self.saved
                .as_ref()
                .and_then(|s| s.draft(p))
                .unwrap_or(&p.result)
        } else {
            &self.plan.rows[self.selected].message
        };
        self.message = cx.new(|cx| Input::document(value, cx));
    }
}
impl Shell {
    pub(super) fn start_rewrite(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let store = self.lib.store.clone();
        let h = &mut self.history;
        h.reset(cx);
        h.active = true;
        h.desk = Some(Desk::new(Action::Rewrite, cx));
        w.focus(&h.focus, cx);
        self.history_job(
            cx,
            move |c| {
                let cat = Arc::new(Catalog::inspect(snap, &c)?);
                let saved = cat.resume(&directory(&cat)?)?;
                let plan = if let Some(v) = &saved {
                    v.plan.clone()
                } else {
                    cat.rebase(&id, &c)?
                };
                let dependents=store.and_then(|store|match flux_git::advanced::stacks::Workspace::dependents(&cat,&store.recovery_dir().with_file_name("stacks-v1")){
                    Ok(v) if v.is_empty()=>None,
                    Ok(v)=>Some(format!("{} stack descendants stay unchanged. Review {} in Stacks after rewriting.",v.len(),display(&v[0]))),
                    Err(_)=>Some("Stack information unavailable. Review dependencies after rewriting.".into())
                });
                Ok((cat, plan, saved,dependents))
            },
            |s, (cat, plan, saved,dependents), cx| {
                if let Some(d) = &mut s.history.desk {
                    let selected = saved.as_ref().map_or(0, |p| p.selected);
                    let onto = cx.new(|cx| {
                        let mut i = Input::new(Field::Single, "Full destination commit ID", cx);
                        i.initialize(&plan.onto);
                        i
                    });
                    let message = cx.new(|cx| Input::document(&plan.rows[selected].message, cx));
                    let notice = if saved.is_some() {
                        "Saved plan loaded · preview to revalidate and recover matching edits"
                    } else {
                        "Oldest first · private preview · save a checkpoint before leaving"
                    };
                    d.rewrite = Some(Planner {
                        cat,
                        plan,
                        selected,
                        onto,
                        message,
                        stop: None,
                        saved,
                        notice: notice.into(),dependents,
                        confirmation: None,
                    })
                }
            },
        )
    }
    fn planner(&mut self) -> Option<&mut Planner> {
        self.history.desk.as_mut()?.rewrite.as_mut()
    }
    pub(super) fn rewrite_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.history.busy {
            return false;
        }
        if !self.history.focus.is_focused(w) {
            if key == "escape" {
                w.focus(&self.history.focus, cx);
                return true;
            }
            return false;
        }
        let Some(r) = self.planner() else {
            return false;
        };
        use Change::*;
        let cmd = match key {
            "escape" if r.stop.is_some() => Back,
            "escape" if r.unsaved(cx) && r.confirmation != Some(Back) => {
                r.confirmation = Some(Back);
                r.notice = "Unsaved message · press S to save or Escape again to leave".into();
                cx.notify();
                return true;
            }
            "escape" => {
                self.history.leave(cx);
                cx.notify();
                return true;
            }
            "s" => Save,
            "1" if r.stop.is_some() => Take(ChoiceKey::Left),
            "2" if r.stop.is_some() => Take(ChoiceKey::Right),
            "3" if r.stop.is_some() => Take(ChoiceKey::Both),
            "enter" if r.stop.is_some() => Continue,
            _ if r.stop.is_some() => return false,
            "up" => Select(r.selected.saturating_sub(1)),
            "down" => Select((r.selected + 1).min(r.plan.rows.len() - 1)),
            "k" => Move(false),
            "j" => Move(true),
            "enter" => Review,
            "w" => Set(Instruction::Reword),
            "f" => Set(Instruction::Fixup),
            "d" => Set(Instruction::Drop),
            "e" => Set(Instruction::Edit),
            "p" => Set(Instruction::Pick),
            "q" => Set(Instruction::Squash),
            _ => return false,
        };
        self.change_plan(cmd, w, cx);
        true
    }
    fn change_plan(&mut self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        use Change::*;
        if self.history.busy {
            return;
        }
        w.focus(&self.history.focus, cx);
        self.history.error = None;
        cx.notify();
        let Some(r) = self.planner() else { return };
        r.capture(cx);
        if matches!(change, Skip | Discard | Back) && r.confirmation != Some(change) {
            r.confirmation = Some(change);
            r.notice = if change == Back {
                "Going back discards unsaved pause edits. Save a checkpoint or repeat to confirm."
            } else if change == Skip {
                "Skip drops the entire paused commit. Repeat to confirm."
            } else {
                "Abort deletes the saved plan and draft. Repeat to confirm."
            }
            .into();
            return;
        }
        r.confirmation = None;
        let i = r.selected;
        match change {
            Select(j) => {
                r.selected = j;
                r.bind(cx)
            }
            Move(down) => {
                let j = if down {
                    (i + 1).min(r.plan.rows.len() - 1)
                } else {
                    i.saturating_sub(1)
                };
                r.plan.rows.swap(i, j);
                r.selected = j
            }
            Set(a) => {
                r.plan.rows[i].action = a;
                if a == Instruction::Reword {
                    r.bind(cx);
                    w.focus(&r.message.focus_handle(cx), cx)
                }
            }
            Auto => {
                let n = r.plan.autosquash();
                r.notice = format!("{n} exact autosquash matches · review order");
                r.bind(cx)
            }
            Take(which) => {
                let Some(p) = r.stop.as_ref().and_then(Preview::pause) else {
                    return;
                };
                let value = r.message.read(cx).value();
                if let Some(region) = p.regions.iter().find(|v| v.locate(value).is_some())
                    && let Ok(next) = region.apply(
                        value,
                        match which {
                            ChoiceKey::Left => Choice::Current,
                            ChoiceKey::Right => Choice::Incoming,
                            ChoiceKey::Both => Choice::Both,
                        },
                    )
                {
                    r.message.update(cx, |v, cx| v.set_value(&next, w, cx))
                } else {
                    r.notice = "No unique unchanged block remains · edit manually".into()
                }
            }
            Back => {
                r.stop = None;
                r.bind(cx)
            }
            Save | Discard => {
                let cat = r.cat.clone();
                let revision = r.saved.as_ref().map_or(0, Checkpoint::revision);
                let draft = r
                    .stop
                    .as_ref()
                    .and_then(Preview::pause)
                    .map(|p| (p, r.message.read(cx).value().to_owned()));
                let cp = match cat.checkpoint(r.plan.clone(), i, revision, draft) {
                    Ok(v) => v,
                    Err(e) => {
                        self.history.error = Some(e.message());
                        return;
                    }
                };
                self.history_job(
                    cx,
                    move |c| {
                        c.check()?;
                        let dir = directory(&cat)?;
                        cat.store_checkpoint(&dir, cp, change == Discard)?;
                        cat.resume(&dir)
                    },
                    move |s, saved, cx| {
                        if change == Discard {
                            s.history.leave(cx)
                        } else if let Some(r) = s.planner() {
                            r.saved = saved;
                            r.notice = "Checkpoint saved locally · plaintext · resume with R".into()
                        }
                    },
                )
            }
            Review | Continue | Skip => {
                if let Some(p) = r.stop.as_ref().and_then(Preview::pause) {
                    if change == Skip {
                        r.plan.rows[p.position].action = Instruction::Drop
                    } else if let Err(e) = r.plan.answer(p, r.message.read(cx).value().to_owned()) {
                        self.history.error = Some(e.message());
                        return;
                    }
                    r.stop = None;
                    r.bind(cx)
                }
                let cat = r.cat.clone();
                let req = r.plan.request();
                self.history_job(
                    cx,
                    move |c| {
                        let p = cat.prepare(req, &c)?;
                        Ok((cat, p))
                    },
                    |s, (cat, p), cx| {
                        if let Some(pos) = p.pause().map(|v| v.position) {
                            if let Some(r) = s.planner() {
                                r.selected = pos;
                                r.stop = Some(p);
                                r.bind(cx);
                                r.notice = "Paused in private index · checkout unchanged".into()
                            }
                        } else if let Some(d) = s.history.desk.as_mut() {
                            d.preview = Some((cat, p))
                        }
                    },
                )
            }
        }
    }
    pub(super) fn rewrite_view(&self, r: &Planner, t: Theme, cx: &mut Context<Self>) -> Div {
        use Change::*;
        let button =
            |label, change| control(t, label, cx, move |s, w, cx| s.change_plan(change, w, cx));
        let mut body = column()
            .p(MD)
            .child(
                row()
                    .flex_wrap()
                    .child("Interactive rebase")
                    .child(meta(t, display(r.plan.branch())))
                    .child(spacer())
                    .child(button("Save checkpoint", Save))
                    .child(button("Abort…", Discard).text_color(t.warning)),
            )
            .child(meta(t, r.notice.clone()))
            .when_some(r.dependents.clone(), |e, h| {
                e.child(meta(t, h).text_color(t.warning))
            })
            .when_some(
                r.saved.as_ref().and_then(Checkpoint::draft_text),
                |v, text| {
                    let text = text.to_owned();
                    v.child(control(
                        t,
                        "Copy checkpoint text for review",
                        cx,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                        },
                    ))
                },
            )
            .child(divider(t));
        if let Some(p) = r.stop.as_ref().and_then(Preview::pause) {
            body = body.child(format!(
                "Step {} / {}   ·   {}",
                p.position + 1,
                r.plan.rows.len(),
                display(&r.plan.rows[p.position].id)
            ));
            if let Some(path) = &p.path {
                let mut panes = row().h(ROW * 3.).flex_none();
                for (i, label) in [
                    (1, "Rebased history"),
                    (0, "Original parent"),
                    (2, "Replayed change"),
                ] {
                    let lines = p.sources[i].clone();
                    let list =
                        uniform_list(("rebase-source", i), lines.len(), move |range, _, _| {
                            range
                                .map(|j| {
                                    meta(t, format!("{}   {}", j + 1, display(&lines[j])))
                                        .h(ROW)
                                        .overflow_hidden()
                                })
                                .collect::<Vec<_>>()
                        })
                        .flex_1();
                    panes = panes.child(
                        column()
                            .bg(t.secondary)
                            .min_w_0()
                            .flex_1()
                            .h_full()
                            .child(meta(t, label).text_color(t.accent))
                            .child(list),
                    )
                }
                body = body
                    .child(panes)
                    .child(display(path))
                    .child(meta(
                        t,
                        "Resolve the next unchanged block or edit manually. Remove all markers.",
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .child(button("Rebased history", Take(ChoiceKey::Left)))
                            .child(button("Replayed change", Take(ChoiceKey::Right)))
                            .child(button("Both", Take(ChoiceKey::Both))),
                    )
            } else {
                body = body.child("Edit commit message")
            }
            body = body
                .child(
                    row()
                        .flex_wrap()
                        .child(button("Back to plan", Back))
                        .child(button("Skip commit…", Skip).text_color(t.warning))
                        .child(spacer())
                        .child(button("Continue", Continue).text_color(t.accent)),
                )
                .child(r.message.clone())
        } else {
            body = body
                .child(
                    row()
                        .child(meta(t, "Onto"))
                        .child(div().min_w_0().flex_1().child(r.onto.clone())),
                )
                .child(meta(t, format!("Original base   {}", r.plan.base())));
            for (i, v) in r.plan.rows.iter().enumerate() {
                let before = r
                    .plan
                    .original()
                    .iter()
                    .position(|o| o == &v.id)
                    .map_or(0, |v| v + 1);
                body = body.child(
                    action(
                        t,
                        ("rewrite", i),
                        cx.listener(move |s, _, w, cx| s.change_plan(Select(i), w, cx)),
                    )
                    .w_full()
                    .justify_start()
                    .when(i == r.selected, |d| d.bg(t.secondary).text_color(t.accent))
                    .when(v.action == Instruction::Drop, |d| d.text_color(t.warning))
                    .child(format!(
                        "{before} → {}    {:8?}    {}    {}",
                        i + 1,
                        v.action,
                        &v.id[..9],
                        display(v.message.lines().next().unwrap_or(""))
                    )),
                )
            }
            let mut actions = row()
                .flex_wrap()
                .child(button("↑ Move", Move(false)))
                .child(button("↓ Move", Move(true)));
            for (label, a) in [
                ("Pick", Instruction::Pick),
                ("Reword", Instruction::Reword),
                ("Edit", Instruction::Edit),
                ("Squash", Instruction::Squash),
                ("Fixup", Instruction::Fixup),
                ("Drop", Instruction::Drop),
            ] {
                actions = actions.child(
                    button(label, Set(a)).when(r.plan.rows[r.selected].action == a, |d| {
                        d.bg(t.secondary).text_color(t.accent)
                    }),
                )
            }
            body = body.child(divider(t)).child(actions);
            if r.plan.rows[r.selected].action == Instruction::Reword {
                body = body.child(r.message.clone())
            }
            body = body
                .child(meta(
                    t,
                    "↑ ↓ select    K J move    W reword    S save    Enter preview",
                ))
                .child(
                    meta(
                        t,
                        "Published history may diverge. Check collaborators before rewriting.",
                    )
                    .text_color(t.warning),
                )
                .child(
                    row()
                        .child(button("Autosquash", Auto))
                        .child(spacer())
                        .child(button("Preview rebase", Review).text_color(t.accent)),
                )
        }
        div()
            .flex_1()
            .min_h_0()
            .child(body.id("rewrite-pane").size_full().overflow_y_scroll())
    }
}
#[cfg(test)]
mod tests {
    use super::{Instruction, Shell};
    use crate::{Session, repository::support::Fixture};
    use flux_ui::Theme;
    use gpui::TestAppContext;
    #[gpui::test]
    fn planner_moves_and_resumes(cx: &mut TestAppContext) {
        let f = Fixture::new();
        for n in ["one", "two", "three"] {
            f.write(n, n);
            f.commit()
        }
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(false));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.update(|_, cx| v.update(cx, |s, cx| s.open_repository(f.root.clone(), cx)));
        for key in ["f3", "down", "r", "j", "e", "s"] {
            cx.run_until_parked();
            cx.simulate_keystrokes(key)
        }
        cx.run_until_parked();
        cx.update(|_, cx| {
            let r = v
                .read(cx)
                .history
                .desk
                .as_ref()
                .unwrap()
                .rewrite
                .as_ref()
                .unwrap();
            assert_eq!(r.plan.rows[1].action, Instruction::Edit);
            assert_eq!(r.plan.rows[1].id, r.plan.original()[0]);
            assert!(r.saved.is_some())
        });
        for key in ["escape", "f3", "r"] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked()
        }
        cx.update(|_, cx| {
            assert!(
                v.read(cx)
                    .history
                    .desk
                    .as_ref()
                    .unwrap()
                    .rewrite
                    .as_ref()
                    .unwrap()
                    .saved
                    .is_some()
            )
        });
    }
}
