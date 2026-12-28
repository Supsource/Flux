use crate::*;
use gpui::{prelude::*, *};
use std::time::Duration;

pub fn row() -> Div {
    div().flex().items_center().gap(SM)
}
pub fn column() -> Div {
    div().flex().flex_col().gap(SM)
}
pub fn spacer() -> Div {
    div().flex_1()
}
pub fn divider(t: Theme) -> Div {
    div().flex_none().w_full().h(HAIR).bg(t.divider)
}
pub fn scroll(id: impl Into<ElementId>) -> Stateful<Div> {
    div().id(id).flex_1().min_h_0().overflow_y_scroll()
}
pub fn toolbar(t: Theme) -> Stateful<Div> {
    row()
        .id("toolbar")
        .role(Role::Toolbar)
        .flex_none()
        .px(MD)
        .h(BAR)
        .bg(t.surface)
        .border_b_1()
        .border_color(t.divider)
}
pub fn status_bar(t: Theme) -> Stateful<Div> {
    row()
        .id("status_bar")
        .role(Role::Status)
        .flex_none()
        .h(CONTROL)
        .px(MD)
        .typeface(Type::Meta)
        .text_color(t.muted)
        .bg(t.panel)
        .border_t_1()
        .border_color(t.divider)
}
pub fn header(t: Theme, title: &'static str) -> Stateful<Div> {
    row()
        .id(title)
        .role(Role::Heading)
        .aria_label(title)
        .typeface(Type::Label)
        .text_color(t.subtle)
        .child(title)
}
pub fn panel_header(t: Theme, title: &'static str) -> Stateful<Div> {
    header(t, title).h(BAR).px(LG)
}
pub fn split_handle(t: Theme) -> Stateful<Div> {
    div()
        .id("split")
        .absolute()
        .right(-HANDLE / 2.)
        .top_0()
        .w(HANDLE)
        .h_full()
        .cursor_col_resize()
        .hover(move |s| s.bg(t.accent))
        .active(move |s| s.bg(t.accent))
}
pub fn empty(t: Theme, title: &'static str, description: &'static str) -> Div {
    column()
        .items_center()
        .child(div().typeface(Type::Title).child(title))
        .child(div().text_color(t.muted).child(description))
}
pub fn badge(t: Theme, label: impl Into<SharedString>) -> Div {
    div()
        .typeface(Type::Meta)
        .text_color(t.subtle)
        .rounded(XS)
        .bg(t.secondary)
        .px(SM)
        .child(label.into())
}
pub fn shortcut(t: Theme, key: &'static str) -> Div {
    div()
        .typeface(Type::Key)
        .text_color(t.muted)
        .rounded(XS)
        .border_1()
        .border_color(t.border)
        .px(XS)
        .child(key)
}
pub fn message(icon: Icon, color: Hsla, text: &'static str) -> Stateful<Div> {
    row()
        .id(text)
        .aria_label(text)
        .role(Role::Status)
        .text_color(color)
        .typeface(Type::Meta)
        .child(icon.draw(color))
        .child(text)
}
pub fn toast(t: Theme, text: &'static str) -> Div {
    row()
        .px(MD)
        .py(SM)
        .bg(t.raised)
        .rounded(RADIUS)
        .border_1()
        .border_color(t.border)
        .child(message(Icon::Check, t.success, text))
}
pub fn progress(t: Theme, fraction: f32) -> Stateful<Div> {
    let ratio = fraction.clamp(0., 1.);
    div()
        .id("progress")
        .role(Role::ProgressIndicator)
        .aria_numeric_value(f64::from(ratio))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(1.)
        .w_full()
        .h(XS)
        .rounded(XS)
        .bg(t.secondary)
        .child(div().rounded(XS).bg(t.accent).h_full().w(relative(ratio)))
}
pub fn spinner(color: Hsla, id: impl Into<ElementId>, reduce_motion: bool) -> AnyElement {
    let glyph = Icon::Spinner.draw(color);
    if reduce_motion {
        return glyph.into_any_element();
    }
    glyph
        .with_animation(
            id,
            Animation::new(Duration::from_millis(900))
                .repeat_synced()
                .with_max_fps(24.),
            |icon, delta| {
                icon.with_transformation(Transformation::rotate(radians(
                    delta * std::f32::consts::TAU,
                )))
            },
        )
        .into_any_element()
}
struct Tip(Theme, SharedString);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        popover(self.0)
            .debug_selector(|| "flux-tooltip".into())
            .px(SM)
            .py(XS)
            .typeface(Type::Tip)
            .text_color(self.0.text)
            .child(self.1.clone())
    }
}
pub fn tooltip(
    t: Theme,
    label: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let label = label.into();
    move |_, cx| cx.new(|_| Tip(t, label.clone())).into()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    Primary,
    Secondary,
    Ghost,
    Destructive,
}
#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Enabled,
    Disabled,
    Loading { reduce_motion: bool },
}

pub fn button(
    t: Theme,
    id: impl Into<ElementId>,
    variant: Variant,
    state: State,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    use Variant::*;
    let (bg, fg, edge) = match variant {
        Primary => (t.accent, t.on_accent, t.accent),
        Secondary => (t.raised, t.text, t.border),
        Ghost => (transparent_black(), t.subtle, transparent_black()),
        Destructive => (t.error, t.on_accent, t.error),
    };
    let base = row()
        .id(id)
        .role(Role::Button)
        .justify_center()
        .flex_none()
        .typeface(Type::Button)
        .h(CONTROL)
        .px(SM)
        .rounded(RADIUS)
        .border_1()
        .border_color(edge)
        .text_color(fg)
        .bg(bg);
    if state != State::Enabled {
        return base
            .bg(t.disabled_bg)
            .border_color(t.divider)
            .text_color(t.disabled)
            .when_some(
                match state {
                    State::Loading { reduce_motion } => Some(reduce_motion),
                    _ => None,
                },
                |el, reduce_motion| el.child(spinner(t.muted, "pending", reduce_motion)),
            );
    }
    let solid = matches!(variant, Primary | Destructive);
    base.tab_index(0)
        .cursor_pointer()
        .hover(move |s| {
            if solid {
                s.opacity(0.9)
            } else {
                s.bg(t.hover).text_color(t.text)
            }
        })
        .active(move |s| {
            if solid {
                s.opacity(0.75)
            } else {
                s.bg(t.active)
            }
        })
        .focus_visible(move |s| s.border_color(t.focus))
        .on_click(click)
}
pub fn action(
    t: Theme,
    id: impl Into<ElementId>,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button(t, id, Variant::Ghost, State::Enabled, click)
}
pub fn icon_button(
    t: Theme,
    icon: Icon,
    label: &'static str,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    action(t, label, click)
        .aria_label(label)
        .debug_selector(move || label.into())
        .tooltip(tooltip(t, label))
        .px_0()
        .w(CONTROL)
        .child(icon.draw(t.subtle))
}
pub fn item(
    t: Theme,
    id: impl Into<ElementId>,
    selected: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    action(t, id, click)
        .h(ROW)
        .justify_start()
        .aria_selected(selected)
        .when(selected, |el| el.bg(t.selected).text_color(t.accent))
}
pub fn tree_item(
    t: Theme,
    id: impl Into<ElementId>,
    depth: usize,
    open: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    item(t, id, false, click)
        .role(Role::TreeItem)
        .aria_expanded(open)
        .pl(SM + LG * depth as f32)
        .child(if open { Icon::Down } else { Icon::Right }.draw(t.subtle))
}
pub fn tabs(t: Theme) -> Stateful<Div> {
    row()
        .id("tabs")
        .role(Role::TabList)
        .gap(XS)
        .border_b_1()
        .border_color(t.divider)
}
pub fn tab(
    t: Theme,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    active: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let title = title.into();
    item(t, id, active, click)
        .role(Role::Tab)
        .aria_label(title.clone())
        .child(div().max_w(MENU).truncate().child(title))
}
pub fn crumb(
    t: Theme,
    label: &'static str,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    row()
        .gap(XS)
        .child(action(t, label, click).aria_label(label).child(label))
        .child(Icon::Right.draw(t.muted))
}

#[derive(Clone, Copy)]
pub enum Choice {
    Checkbox,
    Radio,
    Switch,
    Toggle,
}
pub fn choice(
    t: Theme,
    label: &'static str,
    kind: Choice,
    on: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let base = action(t, label, click)
        .aria_label(label)
        .aria_toggled(if on { Toggled::True } else { Toggled::False });
    let mark = row()
        .justify_center()
        .size(ICON)
        .rounded(XS)
        .border_1()
        .border_color(t.muted)
        .when(on, |e| {
            e.bg(t.accent)
                .border_color(t.accent)
                .text_color(t.on_accent)
        });
    match kind {
        Choice::Checkbox => base
            .role(Role::CheckBox)
            .child(mark.when(on, |e| e.child(Icon::Check.draw(t.on_accent)))),
        Choice::Radio => base
            .role(Role::RadioButton)
            .child(mark.rounded_full().when(on, |e| {
                e.child(div().size(SM).rounded_full().bg(t.on_accent))
            })),
        Choice::Switch => base.role(Role::Switch).child(
            mark.w(CONTROL)
                .rounded_full()
                .px(HAIR)
                .when_else(on, |e| e.justify_end(), |e| e.justify_start())
                .child(
                    div()
                        .rounded_full()
                        .size(MD)
                        .bg(if on { t.on_accent } else { t.muted }),
                ),
        ),
        Choice::Toggle => base.when(on, |e| e.bg(t.selected).text_color(t.accent)),
    }
    .child(label)
}
pub fn segments(t: Theme) -> Stateful<Div> {
    row()
        .gap(XS)
        .p(XS)
        .bg(t.secondary)
        .rounded(RADIUS)
        .id("segments")
        .role(Role::RadioGroup)
}
pub fn segment(
    t: Theme,
    id: &'static str,
    on: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    action(t, id, click)
        .role(Role::RadioButton)
        .aria_label(id)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .when(on, |e| {
            e.bg(t.raised).text_color(t.accent).border_color(t.border)
        })
}
pub fn popover(t: Theme) -> Div {
    column()
        .gap(XS)
        .occlude()
        .bg(t.raised)
        .border_1()
        .border_color(t.border)
        .rounded(SM)
        .p(XS)
}
pub fn dialog(t: Theme, label: &'static str) -> Stateful<Div> {
    popover(t)
        .id("dialog")
        .role(Role::Dialog)
        .aria_label(label)
        .w(DIALOG)
        .p(LG)
        .gap(LG)
}
pub fn menu(t: Theme, at: Point<Pixels>, content: Div) -> impl IntoElement {
    anchored()
        .position(at)
        .snap_to_window_with_margin(SM)
        .child(popover(t).id("menu").role(Role::Menu).child(content))
}
pub fn select(
    t: Theme,
    label: &'static str,
    expanded: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button(
        t,
        "select-trigger",
        Variant::Secondary,
        State::Enabled,
        click,
    )
    .aria_label(label)
    .aria_expanded(expanded)
    .child(label)
    .child(Icon::Down.draw(t.subtle))
}
pub fn cycle(current: usize, count: usize, reverse: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if reverse {
        (current + count - 1) % count
    } else {
        (current + 1) % count
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn wraps_navigation() {
        assert_eq!(super::cycle(0, 3, true), 2);
        assert_eq!(super::cycle(2, 3, false), 0);
        assert_eq!(super::cycle(0, 0, true), 0)
    }
}
