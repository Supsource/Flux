//! Short form fields. Native input offsets are UTF-16, internal offsets are UTF-8.
use crate::*;
use gpui::{prelude::*, *};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

impl Global for Theme {}
#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    Single,
    Multi,
    Search,
}
pub struct Edited;
#[derive(Default)]
struct Editing {
    undo: std::collections::VecDeque<(String, usize)>,
    redo: Vec<(String, usize)>,
    scroll: Option<Point<Pixels>>,
    limit: bool,
}
pub struct Input {
    editing: Option<Box<Editing>>,
    focus: FocusHandle,
    kind: Field,
    label: &'static str,
    text: String,
    anchor: usize,
    caret: usize,
    marked: Option<Range<usize>>,
    dragging: bool,
    lines: Vec<(usize, ShapedLine)>,
    origin: Point<Pixels>,
}
impl EventEmitter<Edited> for Input {}
impl Focusable for Input {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn byte(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (i, ch) in text.char_indices() {
        count += ch.len_utf16();
        if count > units {
            return i;
        }
    }
    text.len()
}
fn previous(s: &str, index: usize) -> usize {
    s[..index]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i)
}
fn next(s: &str, index: usize) -> usize {
    index + s[index..].graphemes(true).next().map_or(0, str::len)
}

impl Input {
    pub fn new(kind: Field, label: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_index(0),
            kind,
            label,
            editing: None,
            text: String::new(),
            anchor: 0,
            caret: 0,
            marked: None,
            dragging: false,
            lines: vec![],
            origin: Point::default(),
        }
    }
    /// Restore a field before first presentation without emitting an edit.
    pub fn initialize(&mut self, value: &str) {
        self.text = value.into();
        self.anchor = self.text.len();
        self.caret = self.anchor;
    }
    pub fn document(text: &str, cx: &mut Context<Self>) -> Self {
        let mut v = Self::new(Field::Multi, "Merge result", cx);
        v.text = text.to_owned();
        v.editing = Some(Box::default());
        v
    }
    pub fn limited(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| e.limit)
    }
    pub fn reveal(&mut self, index: usize, w: &Window, cx: &mut Context<Self>) {
        if self.text.is_char_boundary(index) {
            self.move_to(index, false, w, cx);
            if let Some(e) = &mut self.editing {
                let line = self.text[..index].bytes().filter(|v| *v == 10).count();
                e.scroll = Some(point(px(0.), LINE * line.saturating_sub(1) as f32))
            }
        }
    }
    pub fn find(&mut self, needle: &str, w: &Window, cx: &mut Context<Self>) {
        if needle.is_empty() {
            return;
        }
        if let Some(i) = self.text[self.caret..]
            .find(needle)
            .map(|i| i + self.caret)
            .or_else(|| self.text.find(needle))
        {
            self.anchor = i;
            self.move_to(i + needle.len(), true, w, cx)
        }
    }
    pub fn undo(&mut self, redo: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = &mut self.editing else { return };
        let Some((text, pos)) = (if redo {
            e.redo.pop()
        } else {
            e.undo.pop_back()
        }) else {
            return;
        };
        let old = (std::mem::replace(&mut self.text, text), self.caret);
        if redo {
            e.undo.push_back(old)
        } else {
            e.redo.push(old)
        }
        self.lines.clear();
        self.marked = None;
        self.move_to(pos, false, w, cx);
        w.notify_text_input_changed(&self.focus);
        cx.emit(Edited)
    }
    pub fn value(&self) -> &str {
        &self.text
    }
    pub fn set_value(&mut self, text: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.marked = None;
        self.replace_text_in_range(None, text, w, cx);
    }
    pub fn clear(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.marked = None;
        self.replace_text_in_range(None, "", w, cx);
    }
    fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
    fn bytes(&self, r: Range<usize>) -> Range<usize> {
        byte(&self.text, r.start)..byte(&self.text, r.end.max(r.start))
    }
    fn units(&self, r: Range<usize>) -> Range<usize> {
        self.text[..r.start].encode_utf16().count()..self.text[..r.end].encode_utf16().count()
    }
    fn move_to(&mut self, to: usize, extend: bool, w: &Window, cx: &mut Context<Self>) {
        if !extend {
            self.anchor = to
        }
        if let Some(e) = &mut self.editing {
            e.scroll = None
        }
        self.caret = to;
        w.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn locate(&self, i: usize) -> Point<Pixels> {
        let n = self
            .lines
            .partition_point(|(start, _)| *start <= i)
            .saturating_sub(1);
        let x = self.lines.get(n).map_or(px(0.), |(start, line)| {
            line.x_for_index(i.saturating_sub(*start))
        });
        self.origin + point(x, LINE * n as f32)
    }
    fn hit(&self, p: Point<Pixels>) -> usize {
        if self.text.is_empty() {
            return 0;
        }
        let n = ((p.y - self.origin.y) / LINE).floor() as usize;
        self.lines
            .get(n)
            .map_or(self.text.len(), |(start, l)| {
                start + l.closest_index_for_x(p.x - self.origin.x)
            })
            .min(self.text.len())
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let r = self.selection();
        let multi = self.kind == Field::Multi;
        let c = self.caret;
        if self.marked.is_some() {
            return;
        }
        match k {
            "z" if cmd && self.editing.is_some() => self.undo(m.shift, w, cx),
            "y" if cmd && self.editing.is_some() => self.undo(true, w, cx),
            "tab" if !m.shift && self.editing.is_some() => {
                self.replace_text_in_range(None, "\t", w, cx)
            }
            "a" if cmd => {
                self.anchor = 0;
                self.move_to(self.text.len(), true, w, cx)
            }
            "v" if cmd => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace_text_in_range(None, &text, w, cx)
                }
            }
            "c" | "x" if cmd => {
                if !r.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text[r].to_owned()));
                    if k == "x" {
                        self.replace_text_in_range(None, "", w, cx)
                    }
                }
            }
            "backspace" | "delete" => {
                if r.is_empty() {
                    self.anchor = if k == "delete" {
                        next(&self.text, c)
                    } else {
                        previous(&self.text, c)
                    }
                }
                self.replace_text_in_range(None, "", w, cx)
            }
            "enter" if multi && !cmd => self.replace_text_in_range(None, "\n", w, cx),
            "up" | "down" if multi => {
                let p = self.locate(c) + point(px(0.), if k == "up" { -LINE } else { LINE });
                self.move_to(self.hit(p), m.shift, w, cx);
            }
            "left" | "right" | "home" | "end" => {
                let dest = match k {
                    "left" if !cmd => {
                        if !m.shift && !r.is_empty() {
                            r.start
                        } else {
                            previous(&self.text, c)
                        }
                    }
                    "right" if !cmd => {
                        if !m.shift && !r.is_empty() {
                            r.end
                        } else {
                            next(&self.text, c)
                        }
                    }
                    "home" | "left" => self.text[..c].rfind('\n').map_or(0, |i| i + 1),
                    _ => self.text[c..].find('\n').map_or(self.text.len(), |i| c + i),
                };
                self.move_to(dest, m.shift, w, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }
    fn paint(&mut self, b: Bounds<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        w.handle_input(&self.focus, ElementInputHandler::new(b, cx.entity()), cx);
        let t = *cx.global::<Theme>();
        let empty = self.text.is_empty();
        let display = if empty { self.label } else { &self.text };
        let font = w.text_style().font();
        self.lines.clear();
        let mut index = 0;
        for line in display.split('\n') {
            let run = TextRun {
                len: line.len(),
                font: font.clone(),
                color: if empty {
                    t.muted
                } else if self.editing.is_some()
                    && ["<<<<<<<", "=======", ">>>>>>>", "|||||||"]
                        .iter()
                        .any(|m| line.starts_with(m))
                {
                    t.warning
                } else {
                    t.text
                },
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = w
                .text_system()
                .shape_line(line.to_owned().into(), BODY, &[run], None);
            self.lines.push((index, shaped));
            index += line.len() + 1;
        }
        self.origin = b.origin;
        let cursor = self.locate(self.caret);
        self.origin.x -= (cursor.x + HAIR - b.right()).max(px(0.));
        self.origin.y -= (cursor.y + LINE - b.bottom()).max(px(0.));
        if let Some(e) = &mut self.editing {
            if let Some(scroll) = e.scroll {
                self.origin = b.origin - scroll
            } else {
                e.scroll = Some(b.origin - self.origin)
            }
        }
        let selection = self.selection();
        let focused = self.focus.is_focused(w);
        w.with_content_mask(Some(ContentMask { bounds: b }), |w| {
            for (i, (offset, line)) in self.lines.iter().enumerate() {
                let pos = self.origin + point(px(0.), LINE * i as f32);
                if pos.y + LINE <= b.top() || pos.y >= b.bottom() {
                    continue;
                }
                let end = offset + line.text.len();
                let fragment = |r: &Range<usize>| {
                    let left =
                        line.x_for_index(r.start.saturating_sub(*offset).min(line.text.len()));
                    let right = if r.end > end {
                        line.width + XS
                    } else {
                        line.x_for_index(r.end.saturating_sub(*offset))
                    };
                    Bounds::new(pos + point(left, px(0.)), size(right - left, LINE))
                };
                if focused
                    && !selection.is_empty()
                    && selection.start <= end
                    && selection.end > *offset
                {
                    w.paint_quad(fill(fragment(&selection), t.selected))
                }
                if let Err(err) = line.paint(pos, LINE, TextAlign::Left, None, w, cx) {
                    tracing::warn!(%err,"field paint failed")
                }
                if let Some(mark) = &self.marked
                    && mark.start <= end
                    && mark.end > *offset
                {
                    let mut rect = fragment(mark);
                    rect.origin.y += LINE - HAIR;
                    rect.size.height = HAIR;
                    w.paint_quad(fill(rect, t.accent))
                }
            }
            if focused && selection.is_empty() {
                w.paint_quad(fill(
                    Bounds::new(self.locate(self.caret), size(HAIR, LINE)),
                    t.accent,
                ))
            }
        });
    }
}
impl Render for Input {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let entity = cx.entity();
        row()
            .id("editor")
            .track_focus(&self.focus)
            .tab_index(0)
            .role(if self.kind == Field::Search {
                Role::SearchInput
            } else if self.kind == Field::Multi {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            })
            .aria_label(self.label)
            .aria_value(self.text.clone())
            .aria_placeholder(self.label)
            .w_full()
            .h(if self.editing.is_some() {
                LINE * 8. + SM
            } else if self.kind == Field::Multi {
                LINE * 3. + SM
            } else {
                CONTROL
            })
            .px(SM)
            .bg(t.background)
            .border_1()
            .border_color(t.border)
            .rounded(RADIUS)
            .focus(move |s| s.border_color(t.focus))
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key))
            .when(self.editing.is_some(), |el| {
                el.typeface(Type::Key)
                    .on_scroll(cx.listener(|s, ev: &ScrollEvent, _, cx| {
                        let max = s
                            .lines
                            .iter()
                            .map(|(_, l)| l.width)
                            .fold(px(0.), Pixels::max);
                        if let Some(e) = &mut s.editing {
                            let pos = e.scroll.unwrap_or_default() - ev.delta.pixel_delta(LINE);
                            e.scroll = Some(point(
                                pos.x.clamp(px(0.), max),
                                pos.y
                                    .clamp(px(0.), LINE * s.lines.len().saturating_sub(1) as f32),
                            ));
                            cx.notify();
                            cx.stop_propagation()
                        }
                    }))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    w.focus(&s.focus, cx);
                    s.dragging = true;
                    s.move_to(s.hit(e.position), e.modifiers.shift, w, cx)
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if s.dragging && e.dragging() {
                    s.move_to(s.hit(e.position), true, w, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.dragging = false),
            )
            .when(self.kind == Field::Search, |el| {
                el.child(Icon::Search.draw(t.muted))
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, cx| entity.update(cx, |s, cx| s.paint(b, w, cx)),
                )
                .flex_1()
                .h(if self.editing.is_some() {
                    LINE * 8.
                } else if self.kind == Field::Multi {
                    LINE * 3.
                } else {
                    LINE
                }),
            )
    }
}
impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let bytes = self.bytes(r);
        *adjusted = Some(self.units(bytes.clone()));
        Some(self.text[bytes].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.units(self.selection()),
            reversed: self.caret < self.anchor,
        })
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let selection = self.bytes(r);
        self.anchor = selection.start;
        self.move_to(selection.end, true, w, cx)
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.units(r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        w.notify_text_input_changed(&self.focus);
        cx.notify()
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dest = r
            .map(|v| self.bytes(v))
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selection());
        let clean = if let Some(e) = &mut self.editing {
            e.limit = text.contains(['\r', '\0'])
                || self.text.len() - dest.len() + text.len() > 65536
                || self.text.bytes().filter(|v| *v == 10).count()
                    - self.text[dest.clone()].bytes().filter(|v| *v == 10).count()
                    + text.bytes().filter(|v| *v == 10).count()
                    >= 1024;
            if e.limit {
                cx.notify();
                return;
            }
            if e.undo.len() >= 32 {
                e.undo.pop_front();
            }
            e.undo.push_back((self.text.clone(), self.caret));
            e.redo.clear();
            e.scroll = None;
            text.into()
        } else if self.kind == Field::Multi {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.replace(['\n', '\r'], " ")
        };
        self.caret = dest.start + clean.len();
        self.anchor = self.caret;
        self.text.replace_range(dest, &clean);
        self.lines.clear();
        self.unmark_text(w, cx);
        cx.emit(Edited)
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = r
            .clone()
            .map(|v| self.bytes(v))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection())
            .start;
        self.replace_text_in_range(r, text, w, cx);
        if self.caret > start {
            self.marked = Some(start..self.caret);
            if let Some(sel) = selected {
                let inserted = &self.text[start..self.caret];
                self.anchor = start + byte(inserted, sel.start);
                self.caret = start + byte(inserted, sel.end);
            }
        }
        w.notify_text_input_changed(&self.focus);
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.bytes(r);
        let a = self.locate(r.start);
        let b = self.locate(r.end);
        Some(Bounds::new(
            a,
            size((b.x - a.x).max(HAIR), b.y - a.y + LINE),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.text[..self.hit(p)].encode_utf16().count())
    }
}
#[cfg(test)]
mod tests {
    use super::{byte, next, previous};
    #[test]
    fn unicode_boundaries() {
        let s = "a🌿e\u{301}";
        assert_eq!(byte(s, 2), 1);
        assert_eq!(byte(s, 3), 5);
        assert_eq!(previous(s, s.len()), 5);
        assert_eq!(next(s, 5), s.len());
    }
}
