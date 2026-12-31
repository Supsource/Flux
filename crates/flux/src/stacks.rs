//! Local stack workspace. Workers own the catalog, plans and disk operations.
use crate::{
    repository::display,
    shell::{Overlay, Shell},
};
use flux_git::{Cancel, advanced::stacks::*, branches::Issue, conflict::Choice};
use flux_ui::*;
use gpui::{prelude::*, *};
use std::sync::Arc;
mod hosted;
mod views;
use flux_auth::pulls::stacks::{Report, Review, Step, Target};
#[derive(Clone, Copy, PartialEq)]
enum Form {
    Browse,
    Hosted,
    Archive(u64),
    New,
    Adopt,
    Insert,
    Rename,
    Split,
    Move,
    Base,
    History,
    Restore(u64, usize),
    Abandon,
}
pub struct Panel {
    hosted: hosted::Board,
    pub writing: bool,
    job: Option<Cancel>,
    generation: u64,
    focus: FocusHandle,
    data: Option<Arc<Workspace>>,
    receipt: usize,
    index: usize,
    selected: usize,
    health: Vec<Health>,
    quick: bool,
    form: Form,
    name: Entity<Input>,
    base: Entity<Input>,
    editor: Entity<Input>,
    proposal: Option<Arc<Proposal>>,
    preview: Option<Arc<Plan>>,
    notice: Option<&'static str>,
    links: flux_core::branches::Organization,
}
impl Panel {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        Self {
            hosted: Default::default(),
            writing: false,
            job: None,
            generation: 0,
            focus: cx.focus_handle(),
            data: None,
            receipt: 0,
            index: 0,
            selected: 0,
            health: vec![],
            quick: false,
            form: Form::Browse,
            name: cx.new(|cx| Input::new(Field::Single, "Name", cx)),
            base: cx.new(|cx| Input::new(Field::Single, "Local base branch", cx)),
            editor: cx.new(|cx| Input::document("", cx)),
            proposal: None,
            preview: None,
            notice: None,
            links: Default::default(),
        }
    }
    fn cancel(&mut self) {
        if let Some(c) = self.job.take() {
            c.cancel()
        }
        self.generation += 1
    }
    pub fn close(&mut self, cx: &App) {
        self.cancel();
        let old = (self.data.take(), self.proposal.take(), self.preview.take());
        cx.background_spawn(async move { drop(old) }).detach();
        self.hosted = Default::default();
        self.health.clear();
        self.links = Default::default()
    }
    fn active(&self) -> Option<&Stack> {
        self.data.as_ref()?.stacks().get(self.index)
    }
    fn node(&self) -> Option<&Node> {
        self.active()?.nodes.get(self.selected)
    }
}
enum Done {
    Hosted(Arc<Report>),
    Provider(flux_auth::Error),
    Loaded(
        Arc<Workspace>,
        usize,
        usize,
        Vec<Health>,
        Box<flux_core::branches::Organization>,
        bool,
    ),
    Proposal(Arc<Proposal>),
    Preview(Arc<Plan>),
    Changed(&'static str),
    Saved(&'static str),
}
fn reference(name: &str) -> String {
    format!(
        "refs/heads/{}",
        name.trim()
            .strip_prefix("refs/heads/")
            .unwrap_or(name.trim())
    )
}
fn short(r: &str) -> String {
    display(r.strip_prefix("refs/heads/").unwrap_or(r))
}
impl Shell {
    pub fn stacks(
        &mut self,
        quick: bool,
        tip: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.lib.opening
            || self.stacks.writing
            || self.branches.writing
            || self.trees.writing
            || self.sync.busy()
            || self.review.writing()
            || self.repo.current.is_none()
        {
            return;
        }
        self.open(Overlay::Stacks, w, cx);
        self.stacks.quick = quick;
        self.stacks.index = 0;
        self.stacks.selected = 0;
        self.stack_reload(tip, None, w, cx)
    }
    fn stack_reload(
        &mut self,
        tip: Option<String>,
        notice: Option<&'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let Some(store) = self.lib.store.clone() else {
            self.stacks.notice = Some("A writable profile is required.");
            cx.notify();
            return;
        };
        let p = &mut self.stacks;
        p.hosted = Default::default();
        p.form = Form::Browse;
        p.preview = None;
        p.proposal = None;
        p.data = None;
        p.health.clear();
        let (index, selected) = (p.index, p.selected);
        w.focus(&p.focus, cx);
        self.stack_job(
            false,
            move |c| {
                let links = store
                    .organization(&snap.location.common_dir)
                    .map_err(|_| Issue::Local(flux_git::mutation::Failure::Recovery))?;
                let g =
                    Workspace::open(snap, &store.recovery_dir().with_file_name("stacks-v1"), &c)?;
                let found = tip.as_ref().and_then(|sha| {
                    g.stacks().iter().enumerate().find_map(|(i, s)| {
                        s.nodes
                            .iter()
                            .position(|n| {
                                g.catalog().get(&n.reference).is_some_and(|v| &v.tip == sha)
                            })
                            .map(|j| (i, j))
                    })
                });
                let (i, j) =
                    found.unwrap_or((index.min(g.stacks().len().saturating_sub(1)), selected));
                let (selected, rows) = if let Some(s) = g.stacks().get(i) {
                    (
                        j.min(s.nodes.len().saturating_sub(1)),
                        g.health(s.id, &c).unwrap_or_default(),
                    )
                } else {
                    (0, vec![])
                };
                Ok(Done::Loaded(
                    Arc::new(g),
                    i,
                    selected,
                    rows,
                    Box::new(links),
                    tip.is_some() && found.is_none(),
                ))
            },
            w,
            cx,
        );
        self.stacks.notice = notice;
    }
    fn stack_job(
        &mut self,
        write: bool,
        task: impl FnOnce(Cancel) -> Result<Done, Issue> + Send + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, snap)) = self.repo.current.clone() else {
            return;
        };
        let p = &mut self.stacks;
        if p.writing {
            return;
        }
        p.cancel();
        let generation = p.generation;
        let token = Cancel::default();
        p.job = Some(token.clone());
        p.writing = write;
        p.notice = None;
        let job = cx.background_spawn(async move { task(token) });
        cx.spawn_in(w, async move |weak, cx| {
            let result = job.await;
            let _ = weak.update_in(cx, |s, w, cx| {
                let p = &mut s.stacks;
                if generation != p.generation {
                    return;
                }
                p.job = None;
                p.writing = false;
                cx.notify();
                if s.overlay != Some(Overlay::Stacks) {
                    return;
                }
                if s.repo.current.as_ref().is_none_or(|(_, v)| {
                    v.location != snap.location
                        || !write && v.metadata.references != snap.metadata.references
                }) {
                    p.notice = Some("Checkout or references changed. Refresh before continuing.");
                    p.data = None;
                    return;
                }
                match result {
                    Err(e) => {
                        p.notice = Some(e.message());
                        if write {
                            p.preview = None;
                            p.proposal = None;
                            p.data = None;
                            s.refresh(flux_git::Refresh::Full, cx)
                        }
                    }
                    Ok(Done::Hosted(report)) => {
                        p.hosted.report = Some(report);
                        p.hosted.confirm = None;
                        p.hosted.editing = false;
                        w.focus(&p.focus, cx)
                    }
                    Ok(Done::Provider(e)) => {
                        p.notice = Some(e.message());
                        p.hosted.confirm = None;
                        if write {
                            s.refresh(flux_git::Refresh::Full, cx)
                        }
                    }
                    Ok(Done::Loaded(g, i, j, h, links, miss)) => {
                        p.index = i;
                        p.selected = j;
                        p.health = h;
                        p.links = *links;
                        p.data = Some(g);
                        if miss {
                            p.notice = Some("No stack branch currently points to that commit.")
                        }
                    }
                    Ok(Done::Proposal(r)) => {
                        p.proposal = Some(r);
                        w.focus(&p.focus, cx)
                    }
                    Ok(Done::Preview(plan)) => {
                        if let Some(text) = plan.text() {
                            p.editor = cx.new(|cx| Input::document(text, cx));
                        }
                        p.preview = Some(plan);
                        w.focus(&p.focus, cx)
                    }
                    Ok(Done::Changed(msg)) => {
                        s.dismiss(w, cx);
                        s.lib.message = Some(msg.into());
                        s.branches.invalidate();
                        s.refresh(flux_git::Refresh::Full, cx)
                    }
                    Ok(Done::Saved(msg)) => s.stack_reload(None, Some(msg), w, cx),
                }
            });
        })
        .detach();
        cx.notify()
    }
    fn stack_form(&mut self, form: Form, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.stacks;
        if p.writing {
            return;
        }
        p.cancel();
        p.preview = None;
        p.proposal = None;
        p.receipt = 0;
        p.hosted = Default::default();
        p.form = form;
        p.notice = None;
        let name = if form == Form::Rename {
            p.active().map(|s| s.name.clone()).unwrap_or_default()
        } else {
            String::new()
        };
        let base = p
            .data
            .as_ref()
            .and_then(|g| g.catalog().head())
            .filter(|e| e.local())
            .map(|e| e.name())
            .unwrap_or("main");
        p.name.update(cx, |v, cx| v.set_value(&name, w, cx));
        p.base.update(cx, |v, cx| v.set_value(base, w, cx));
        if matches!(
            form,
            Form::Browse | Form::History | Form::Abandon | Form::Hosted | Form::Archive(_)
        ) {
            w.focus(&p.focus, cx)
        } else {
            w.focus(&p.name.focus_handle(cx), cx)
        }
        cx.notify()
    }
    fn stack_edit(&mut self, edit: Edit, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let Some(g) = p.data.clone() else { return };
        let id = p.active().map_or(0, |s| s.id);
        self.stack_job(
            false,
            move |c| Ok(Done::Proposal(Arc::new(g.propose(id, edit, &c)?))),
            w,
            cx,
        )
    }
    fn stack_preview(&mut self, order: Order, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let (Some(g), Some(s)) = (p.data.clone(), p.active()) else {
            return;
        };
        let id = s.id;
        self.stack_job(
            false,
            move |c| {
                Ok(Done::Preview(Arc::new(
                    g.preview(&g.draft(id, order)?, &c)?,
                )))
            },
            w,
            cx,
        )
    }
    fn stack_submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let Some(g) = p.data.clone() else { return };
        let name = p.name.read(cx).value().trim().to_owned();
        let branch = reference(&name);
        let edit = match p.form {
            Form::New => Edit::Create {
                name,
                base: reference(p.base.read(cx).value()),
            },
            Form::Rename => Edit::Rename(name),
            Form::Split => Edit::Split {
                index: p.selected,
                name,
            },
            Form::Move => {
                let Some(dest) = g.stacks().iter().find(|s| s.name == name) else {
                    self.stacks.notice = Some("Enter an existing stack name.");
                    cx.notify();
                    return;
                };
                Edit::MoveLeaf(dest.id)
            }
            Form::Base => return self.stack_preview(Order::Base(branch), w, cx),
            Form::Adopt | Form::Insert => Edit::Adopt {
                branch,
                index: if p.form == Form::Insert {
                    p.selected
                } else {
                    p.active().map_or(0, |s| s.nodes.len())
                },
            },
            Form::Restore(id, index) => {
                return self.stack_job(
                    true,
                    move |c| {
                        g.recover(id, index, name, &c)?;
                        Ok(Done::Changed("Recovery branch created."))
                    },
                    w,
                    cx,
                );
            }
            Form::Archive(id) => {
                return self.stack_job(
                    true,
                    move |c| {
                        g.archive(id, &c)?;
                        Ok(Done::Saved("Receipt archived. Protection refs retained."))
                    },
                    w,
                    cx,
                );
            }
            Form::Abandon => {
                return self.stack_job(
                    true,
                    move |_| {
                        g.abandon()?;
                        Ok(Done::Saved("Checkpoint removed. Git unchanged."))
                    },
                    w,
                    cx,
                );
            }
            _ => return,
        };
        self.stack_edit(edit, w, cx)
    }
    fn stack_compare(&mut self, cumulative: bool, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let (Some(g), Some(s), Some(n)) = (&p.data, p.active(), p.node()) else {
            return;
        };
        let Some(e) = g.catalog().get(&n.reference) else {
            return;
        };
        let Some(base) = s.parent(p.selected) else {
            return;
        };
        self.stack_comparison(
            if cumulative {
                s.base.clone()
            } else {
                base.into()
            },
            n.reference.clone(),
            e.tip.clone(),
            w,
            cx,
        )
    }
    fn stack_choice(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let Some(stop) = p.preview.as_ref().and_then(|v| v.pause()) else {
            return;
        };
        let value = p.editor.read(cx).value();
        if let Some(region) = stop.regions.iter().find(|r| r.locate(value).is_some())
            && let Ok(next) = region.apply(value, choice)
        {
            p.editor.update(cx, |v, cx| v.set_value(&next, w, cx))
        }
    }
    fn stack_save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let (Some(g), Some(plan)) = (p.data.clone(), p.preview.clone()) else {
            return;
        };
        let answer = plan.pause().map(|_| p.editor.read(cx).value().to_owned());
        self.stack_job(
            true,
            move |_| {
                g.save_checkpoint(&plan, answer)?;
                Ok(Done::Saved("Private checkpoint saved. Git unchanged."))
            },
            w,
            cx,
        )
    }
    fn stack_confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &self.stacks;
        let Some(g) = p.data.clone() else { return };
        if let Some(change) = p.proposal.clone() {
            if p.form == Form::New {
                self.stacks.index = g.stacks().len();
                self.stacks.selected = 0;
            }
            self.stack_job(
                true,
                move |c| {
                    g.accept(&change, &c)?;
                    Ok(Done::Saved("Dependencies saved. Git unchanged."))
                },
                w,
                cx,
            )
        } else if let Some(plan) = p.preview.clone() {
            if plan.pause().is_some() {
                let text = p.editor.read(cx).value().to_owned();
                self.stack_job(
                    false,
                    move |c| Ok(Done::Preview(Arc::new(g.preview(&plan.answer(text)?, &c)?))),
                    w,
                    cx,
                )
            } else {
                self.stack_job(
                    true,
                    move |c| {
                        g.publish(&plan, &c)?;
                        Ok(if plan.record().changes.is_empty() {
                            Done::Saved("Dependencies saved. Git unchanged.")
                        } else {
                            Done::Changed("Local refs verified.")
                        })
                    },
                    w,
                    cx,
                )
            }
        }
    }
    pub fn stack_key(
        &mut self,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = &mut self.stacks;
        if key == "tab" {
            if shift {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
            if !p.focus.contains_focused(w, cx) {
                w.focus(&p.focus, cx);
                w.focus_next(cx)
            }
            return true;
        }
        if shift && key == "enter" && p.proposal.is_some() && p.job.is_none() {
            self.stack_confirm(w, cx);
            return true;
        }
        if p.job.is_some() || p.preview.is_some() || p.proposal.is_some() {
            return false;
        }
        #[cfg(all(debug_assertions, feature = "stack-fixtures"))]
        if p.form == Form::Hosted
            && !p.hosted.editing
            && let Ok(scene @ 1..=9) = key.parse::<u8>()
            && let (Some(g), Some(stack)) = (p.data.clone(), p.active())
        {
            let id = stack.id;
            self.stack_job(
                false,
                move |c| {
                    Ok(
                        match flux_auth::pulls::stacks::fixture::inspect(&g, id, scene, &c) {
                            Ok(v) => Done::Hosted(Arc::new(v)),
                            Err(e) => Done::Provider(e),
                        },
                    )
                },
                w,
                cx,
            );
            return true;
        }
        if p.form == Form::Hosted
            && !p.hosted.editing
            && p.hosted.confirm.is_none()
            && p.focus.is_focused(w)
            && let Some(report) = &p.hosted.report
        {
            let len = report.rows().len();
            match key {
                "up" | "down" if len > 0 => {
                    p.selected = (p.selected + if key == "up" { len - 1 } else { 1 }) % len;
                    cx.notify();
                    return true;
                }
                "enter" => {
                    self.hosted_review(w, cx);
                    return true;
                }
                _ => (),
            }
        }
        if p.form != Form::Browse {
            if key == "enter"
                && matches!(
                    p.form,
                    Form::New
                        | Form::Split
                        | Form::Move
                        | Form::Rename
                        | Form::Adopt
                        | Form::Insert
                        | Form::Base
                )
            {
                self.stack_submit(w, cx);
                return true;
            }
            return false;
        }
        let Some(g) = p.data.clone() else {
            return false;
        };
        let len = p.active().map_or(0, |s| s.nodes.len());
        match key {
            "left" | "right" if g.stacks().len() > 1 => {
                let n = g.stacks().len();
                p.index = (p.index + if key == "left" { n - 1 } else { 1 }) % n;
                p.selected = 0;
                self.stack_reload(None, None, w, cx)
            }
            "up" | "down" if len > 0 => {
                p.selected = (p.selected + if key == "up" { len - 1 } else { 1 }) % len
            }
            "h" if len > 0 => self.stack_form(Form::Hosted, w, cx),
            "n" if g.pending().is_none() && g.checkpoint().is_none() => {
                self.stack_form(Form::New, w, cx)
            }
            "a" if p.active().is_some() && g.pending().is_none() && g.checkpoint().is_none() => {
                self.stack_form(Form::Adopt, w, cx)
            }
            "r" if len > 0 && g.checkpoint().is_none() && g.pending().is_none() => {
                self.stack_preview(Order::From(0), w, cx)
            }
            "enter" if p.focus.is_focused(w) => self.stack_compare(false, w, cx),
            _ => return false,
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, Shell, Theme};
    use crate::{Session, repository::support::Fixture};
    use gpui::{TestAppContext, px, size};
    #[gpui::test]
    fn stack_review_and_reopen(cx: &mut TestAppContext) {
        let f = Fixture::new();
        f.write("file", "first");
        f.commit();
        f.git(&["branch", "topic"]);
        let store = Arc::new(flux_core::Storage::isolated(
            f.root.with_file_name("profile"),
        ));
        let _guard = store.lock_profile().unwrap();
        cx.update(|cx| {
            cx.set_global(Session::default());
            cx.set_global(Theme::new(true));
            cx.set_reduce_motion(true)
        });
        let (v, cx) = cx.add_window_view(Shell::new);
        cx.simulate_resize(size(px(840.), px(600.)));
        cx.update(|_, cx| {
            v.update(cx, |s, cx| {
                s.lib.store = Some(store);
                s.open_repository(f.root.clone(), cx)
            })
        });
        cx.run_until_parked();
        for keys in [
            "f1",
            "n t e s t enter",
            "shift-enter",
            "a t o p i c enter",
            "shift-enter",
            "escape shift-f1",
        ] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked()
        }
        cx.update(|_, cx| {
            let p = &v.read(cx).stacks;
            assert!(p.quick);
            assert_eq!(p.node().unwrap().reference, "refs/heads/topic");
            cx.set_global(Theme::new(false))
        });
        cx.simulate_keystrokes("h");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let p = &v.read(cx).stacks;
            assert!(p.form == super::Form::Hosted);
            assert!(p.hosted.report.is_none() && p.job.is_none())
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|_, cx| assert!(v.read(cx).stacks.data.is_none()))
    }
}
