//! GPUI row painting, sticky gutters and source byte hit testing.
use super::actions::copy;
use super::*;
use std::rc::Rc;
impl Shell {
    pub(super) fn code(&self, t: Theme, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let weak = cx.weak_entity();
        let n = r.cache.layout.as_ref().map_or(0, |l| l.rows.len());
        column()
            .relative()
            .gap_0()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                let dx = f32::from(e.delta.pixel_delta(LINE).x);
                s.review.pan(-dx, s.lib.data.review, cx);
            }))
            .child(
                uniform_list("code", n, move |range, _, cx| {
                    let Some(v) = weak.upgrade() else {
                        return vec![];
                    };
                    let s = v.read(cx);
                    let r = &s.review;
                    let p = s.lib.data.review;
                    let (Some(l), Some(text)) =
                        (&r.cache.layout, r.cache.doc.as_ref().and_then(|d| d.text()))
                    else {
                        return vec![];
                    };
                    let paint = Paint {
                        t,
                        p,
                        r,
                        l,
                        text,
                        v: &v,
                    };
                    range
                        .filter_map(|i| l.rows.get(i).map(|line| paint.line(i, line)))
                        .collect()
                })
                .track_scroll(&r.tab.scroll)
                .flex_1()
                .min_h_0(),
            )
            .when(r.cache.layout.as_ref().is_some_and(|l| l.split), |e| {
                e.child(
                    split_handle(t)
                        .right(px(r.viewport() * (1. - r.ratio)) - HANDLE / 2.)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, _| {
                                s.review.resizing = Some((e.position.x, s.review.ratio))
                            }),
                        ),
                )
            })
    }
}
struct Paint<'a> {
    t: Theme,
    p: ReviewPreferences,
    r: &'a Review,
    l: &'a Layout,
    text: &'a diff::Text,
    v: &'a Entity<Shell>,
}
impl Paint<'_> {
    fn line(&self, i: usize, line: &Visual) -> Div {
        let t = self.t;
        let l = self.l;
        let v = self.v.clone();
        let base = row()
            .w(px(self.r.viewport()))
            .typeface(Type::Code)
            .text_size(px(self.p.font()))
            .line_height(px(self.p.font() + 8.))
            .gap_0()
            .h(px(self.p.font() + 8.))
            .overflow_hidden();
        match line.row {
            Row::Header(h) => div().child(
                base.bg(t.selected)
                    .text_color(t.accent)
                    .px(MD)
                    .child(h.label())
                    .child(spacer())
                    .when_some(self.r.partial_label(), |e, label| {
                        let entity = v.clone();
                        e.child(
                            div()
                                .id(("act-hunk", i))
                                .typeface(Type::Label)
                                .cursor_pointer()
                                .hover(move |e| e.text_color(t.text))
                                .child(format!("{label} hunk"))
                                .on_click(move |_, w, cx| {
                                    cx.stop_propagation();
                                    entity.update(cx, |s, cx| {
                                        s.review.hunk = hunk_at(&s.review, i);
                                        s.write_action(
                                            if label == "Stage" {
                                                Write::StageHunk
                                            } else {
                                                Write::UnstageHunk
                                            },
                                            w,
                                            cx,
                                        )
                                    })
                                }),
                        )
                    })
                    .child(div().ml(MD).typeface(Type::Meta).child("Copy hunk"))
                    .id(("hunk", i))
                    .cursor_pointer()
                    .on_click(move |_, w, cx| {
                        v.update(cx, |s, cx| {
                            s.review.hunk = hunk_at(&s.review, i);
                            s.review_action(Hunk, w, cx)
                        })
                    }),
            ),
            Row::Gap { start, len } => base.bg(t.panel).justify_center().child(
                div()
                    .id(("gap", i))
                    .cursor_pointer()
                    .typeface(Type::Meta)
                    .text_color(t.muted)
                    .hover(move |e| e.text_color(t.accent))
                    .child(format!(
                        "↕   Show {len} unchanged line{}",
                        if len == 1 { "" } else { "s" }
                    ))
                    .on_click(move |_, w, cx| {
                        v.update(cx, |s, cx| s.review_action(Gap(start), w, cx))
                    }),
            ),
            Row::Line(data) => {
                if l.split {
                    base.child(self.cell(i, line, data, 0))
                        .child(div().w(HAIR).h_full().bg(t.divider))
                        .child(self.cell(i, line, data, 1))
                } else {
                    base.child(self.cell(i, line, data, usize::from(data.number[1].is_some())))
                }
            }
        }
    }
    fn cell(&self, i: usize, line: &Visual, data: diff::Line, side: usize) -> Div {
        let t = self.t;
        let v = self.v.clone();
        let p = self.p;
        let width = px(if self.l.split {
            (self.r.viewport() - 1.)
                * if side == 0 {
                    self.r.ratio
                } else {
                    1. - self.r.ratio
                }
        } else {
            self.r.viewport()
        });
        let Some(part) = line.parts[side].clone() else {
            return div().flex_none().w(width).h_full().bg(t.panel);
        };
        let Some(n) = data.number[side] else {
            return div();
        };
        let src = &self.text.sources[side];
        let (bg, fg, sign) = if data.kind == diff::Kind::Context {
            (t.background, t.muted, " ")
        } else if side == 0 {
            (t.git.removed_line, t.git.deleted, "−")
        } else {
            (t.git.added_line, t.git.added, "+")
        };
        let mut cell = row()
            .flex_none()
            .w(width)
            .min_w_0()
            .h_full()
            .gap_0()
            .bg(bg)
            .overflow_hidden();
        for (j, n) in data.number.iter().enumerate() {
            if self.l.split && j != side {
                continue;
            }
            let v = v.clone();
            let num = *n;
            cell = cell.child(
                div()
                    .id(("number", 4 * i + 2 * side + j))
                    .w(px(GUTTER))
                    .flex_none()
                    .pr(SM)
                    .typeface(Type::Key)
                    .text_right()
                    .text_color(t.muted)
                    .when_some(num.filter(|_| line.first), |el, k| {
                        el.cursor_pointer()
                            .hover(move |e| e.text_color(t.accent))
                            .child((k + 1).to_string())
                            .on_click(move |_, _, cx| {
                                v.update(cx, |s, cx| {
                                    if let Some(txt) =
                                        s.review.cache.doc.as_ref().and_then(|d| d.text())
                                        && k < txt.sources[j].lines()
                                    {
                                        copy(txt.sources[j].line(k).to_owned(), cx)
                                    }
                                })
                            })
                    }),
            );
        }
        let hits = &self.l.hits;
        let highlights = &self.text.inline[side];
        let syntax = self
            .r
            .cache
            .colors
            .as_ref()
            .map_or(&[][..], |v| v[side].as_slice());
        let mut h = hits.partition_point(|a| a.row < i.saturating_sub(1));
        let mut x = highlights.partition_point(|a| a.end <= part.start);
        let mut y = syntax.partition_point(|a| a.range.end <= part.start);
        let mut out = String::new();
        let mut map = vec![];
        let mut runs: Vec<(Range<usize>, HighlightStyle)> = vec![];
        for (offset, ch) in src.text[part.clone()].char_indices() {
            let pos = part.start + offset;
            let start = out.len();
            match ch {
                '\t' => out.push_str(if p.spaces { "→   " } else { "    " }),
                ' ' if p.spaces => out.push('·'),
                c if c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') =>
                {
                    out.extend(c.escape_default())
                }
                _ => out.push(ch),
            }
            map.push((start, pos));
            while x < highlights.len() && highlights[x].end <= pos {
                x += 1
            }
            while y < syntax.len() && syntax[y].range.end <= pos {
                y += 1
            }
            while h < hits.len()
                && hits[h].row <= i
                && (hits[h].side != side || hits[h].range.end <= pos)
            {
                h += 1
            }
            let mut style = HighlightStyle::default();
            if !p.plain
                && let Some(span) = syntax.get(y)
                && span.range.contains(&pos)
            {
                use syntax::Tone::*;
                style.color = Some(match span.tone {
                    Keyword | Type => t.git.renamed,
                    String => t.git.added,
                    Number | Constant => t.git.modified,
                    Comment => t.muted,
                    Function => t.info,
                    Property => t.accent,
                })
            }
            if !p.no_inline && highlights.get(x).is_some_and(|r| r.contains(&pos)) {
                style.background_color = Some(if side == 0 {
                    t.git.removed
                } else {
                    t.git.inserted
                })
            }
            if hits
                .get(h)
                .is_some_and(|hit| hit.side == side && hit.range.contains(&pos))
            {
                style.color = Some(t.background);
                style.background_color = Some(if h == self.r.hit { t.accent } else { t.warning })
            }
            if self
                .r
                .selection
                .is_some_and(|(k, a, b)| side == k && (a.min(b)..a.max(b)).contains(&pos))
            {
                style.color = Some(t.on_accent);
                style.background_color = Some(t.accent)
            }
            if let Some((range, old)) = runs.last_mut()
                && *old == style
            {
                range.end = out.len()
            } else {
                runs.push((start..out.len(), style))
            }
        }
        map.push((out.len(), part.end));
        if part.end == src.text.len() && !src.text.ends_with('\n') {
            let start = out.len();
            out.push_str("   ↵ No newline");
            runs.push((
                start..out.len(),
                HighlightStyle {
                    color: Some(t.muted),
                    ..Default::default()
                },
            ))
        }
        let styled = StyledText::new(out).with_highlights(runs);
        let layout = styled.layout().clone();
        let end = part.end;
        let locate = Rc::new(move |pos| {
            let i = layout.index_for_position(pos).unwrap_or_else(|i| i);
            map.get(map.partition_point(|(b, _)| *b <= i).saturating_sub(1))
                .map_or(end, |v| v.1)
        });
        let start = locate.clone();
        let entity = v.clone();
        let mark = v.clone();
        cell.child(
            div()
                .flex_none()
                .text_color(fg)
                .w(LINE)
                .when(
                    data.kind != diff::Kind::Context && self.r.partial_label().is_some(),
                    |e| {
                        e.cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                                mark.update(cx, |s, cx| {
                                    s.review.mark_line(side, n, event.modifiers.shift);
                                    cx.notify()
                                })
                            })
                    },
                )
                .when(self.r.writes.marks.contains(&(side, n)), |e| {
                    e.bg(t.accent).text_color(t.on_accent)
                })
                .child(if line.first { sign } else { " " }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .cursor_text()
                .debug_selector(move || format!("source-{i}-{side}"))
                .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                    entity.update(cx, |s, cx| {
                        let pos = start(e.position);
                        let r = &mut s.review;
                        w.focus(&r.focus, cx);
                        let anchor = r
                            .selection
                            .filter(|(k, _, _)| e.modifiers.shift && *k == side)
                            .map_or(pos, |(_, a, _)| a);
                        r.selecting = true;
                        r.selection = Some((side, anchor, pos));
                        r.hunk = hunk_at(r, i);
                        cx.notify()
                    })
                })
                .on_mouse_move(move |e, _, cx| {
                    if e.dragging() {
                        v.update(cx, |s, cx| {
                            if s.review.selecting
                                && let Some((k, _, b)) = &mut s.review.selection
                                && *k == side
                            {
                                *b = locate(e.position);
                                cx.notify()
                            }
                        })
                    }
                })
                .child(div().ml(px(-self.r.x)).whitespace_nowrap().child(styled)),
        )
    }
}
fn hunk_at(r: &Review, i: usize) -> usize {
    r.cache.layout.as_ref().map_or(0, |l| {
        l.hunks.partition_point(|&j| j <= i).saturating_sub(1)
    })
}

impl Review {
    pub(super) fn pan(&mut self, delta: f32, p: ReviewPreferences, cx: &mut Context<Shell>) {
        if let Some(l) = &self.cache.layout
            && delta != 0.
            && !p.wrap
        {
            let available = self.viewport()
                * if l.split {
                    self.ratio.min(1. - self.ratio)
                } else {
                    1.
                };
            let max = (l.width as f32 * p.font() * 0.64 + 128. - available).max(0.);
            self.x = (self.x + delta).clamp(0., max);
            cx.notify()
        }
    }
}
