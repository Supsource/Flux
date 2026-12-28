use super::*;
use gix_imara_diff::{Algorithm, Diff, InternedInput};
use std::{collections::HashSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug)]
pub struct Source {
    pub text: String,
    starts: Vec<usize>,
    pub lfs: bool,
}
impl Source {
    pub fn lines(&self) -> usize {
        self.starts.len() - 1
    }
    /// One-based reference for source selection and clipboard actions.
    pub fn line_number(&self, byte: usize) -> usize {
        self.starts[..self.lines()]
            .partition_point(|&v| v <= byte)
            .max(1)
    }
    pub fn offset(&self, i: usize) -> usize {
        self.starts[i]
    }
    pub fn line(&self, i: usize) -> &str {
        &self.text[self.starts[i]..self.starts[i + 1]]
    }
    pub fn ending(&self) -> &'static str {
        if self.text.is_empty() {
            "Empty"
        } else if !self.text.ends_with('\n') {
            "No final newline"
        } else if self.text.ends_with("\r\n") {
            "CRLF"
        } else {
            "LF"
        }
    }
    fn new(text: String) -> std::result::Result<Self, Limit> {
        let mut starts = vec![0];
        let mut n = 0;
        for line in text.split_inclusive('\n') {
            if line.len() > MAX_LINE {
                return Err(Limit::LongLine);
            }
            if starts.len() > MAX_LINES {
                return Err(Limit::Lines);
            }
            n += line.len();
            starts.push(n)
        }
        let lfs = text.starts_with("version https://git-lfs.github.com/spec/v1")
            && text.contains("\noid sha256:");
        Ok(Self { text, starts, lfs })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Context,
    Removed,
    Added,
    Pair,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub number: [Option<usize>; 2],
    pub kind: Kind,
}
#[derive(Debug, Clone, Copy)]
pub struct Hunk {
    pub start: [usize; 2],
    pub count: [usize; 2],
}
impl Hunk {
    pub fn label(self) -> String {
        let [a, b] = self.start;
        let [x, y] = self.count;
        format!(
            "@@ -{},{} +{},{} @@",
            a + usize::from(x > 0),
            x,
            b + usize::from(y > 0),
            y
        )
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Row {
    Header(Hunk),
    Gap { start: usize, len: usize },
    Line(Line),
}
#[derive(Debug)]
pub struct Text {
    pub sources: [Source; 2],
    pub added: u32,
    pub removed: u32,
    edits: Vec<[Range<usize>; 2]>,
    /// Absolute UTF-8 byte offsets in each source.
    pub inline: [Vec<Range<usize>>; 2],
}
impl Text {
    /// Project the same edit script into either layout. All internal indices are zero-based.
    pub fn rows(&self, split: bool, context: usize, expanded: &HashSet<usize>) -> Vec<Row> {
        let mut rows = vec![];
        let mut last = [0, 0];
        let mut header = None;
        let equal = |rows: &mut Vec<Row>, [a, b]: [usize; 2], range: Range<usize>| {
            rows.extend(range.map(|i| {
                Row::Line(Line {
                    number: [Some(a + i), Some(b + i)],
                    kind: Kind::Context,
                })
            }));
        };
        let mut start = [0, 0];
        for i in 0..=self.edits.len() {
            let edit = self.edits.get(i);
            let end = edit.map_or(
                [self.sources[0].lines(), self.sources[1].lines()],
                |[a, b]| [a.start, b.start],
            );
            let n = end[0] - last[0];
            let top = if i == 0 { 0 } else { context.min(n) };
            let bottom = if edit.is_some() {
                context.min(n - top)
            } else {
                0
            };
            let gap = n - top - bottom;
            if gap > 0 && !expanded.contains(&last[0]) && context != usize::MAX {
                equal(&mut rows, last, 0..top);
                if let Some(at) = header.take() {
                    rows[at] = Row::Header(Hunk {
                        start,
                        count: [last[0] + top - start[0], last[1] + top - start[1]],
                    })
                }
                rows.push(Row::Gap {
                    start: last[0],
                    len: gap,
                });
                last = [end[0] - bottom, end[1] - bottom];
            }
            if header.is_none() && edit.is_some() {
                start = last;
                header = Some(rows.len());
                rows.push(Row::Header(Hunk {
                    start,
                    count: [0, 0],
                }))
            }
            equal(&mut rows, last, 0..end[0] - last[0]);
            let Some([a, b]) = edit else {
                if let Some(at) = header {
                    rows[at] = Row::Header(Hunk {
                        start,
                        count: [end[0] - start[0], end[1] - start[1]],
                    })
                }
                break;
            };
            if split {
                for j in 0..a.len().max(b.len()) {
                    let old = (j < a.len()).then_some(a.start + j);
                    let new = (j < b.len()).then_some(b.start + j);
                    rows.push(Row::Line(Line {
                        number: [old, new],
                        kind: if old.is_none() {
                            Kind::Added
                        } else if new.is_none() {
                            Kind::Removed
                        } else {
                            Kind::Pair
                        },
                    }))
                }
            } else {
                rows.extend(a.clone().map(|v| {
                    Row::Line(Line {
                        number: [Some(v), None],
                        kind: Kind::Removed,
                    })
                }));
                rows.extend(b.clone().map(|v| {
                    Row::Line(Line {
                        number: [None, Some(v)],
                        kind: Kind::Added,
                    })
                }));
            }
            last = [a.end, b.end];
        }
        rows
    }
}
pub(super) fn compare_text(a: String, b: String, ignore_space: bool, c: &Cancel) -> Result<Body> {
    let arrays = match (Source::new(a), Source::new(b)) {
        (Ok(a), Ok(b)) => [a, b],
        (Err(e), _) | (_, Err(e)) => return Ok(Body::Limited(e)),
    };
    let [a, b] = &arrays;
    let mut tokens = InternedInput::default();
    let normalize = |s: &str| {
        s.chars()
            .filter(|ch| !ch.is_whitespace() || *ch == '\n')
            .collect::<String>()
    };
    let mut normalized = [vec![], vec![]];
    if ignore_space {
        for (side, src) in arrays.iter().enumerate() {
            for l in src.text.split_inclusive('\n') {
                c.check()?;
                normalized[side].push(normalize(l))
            }
        }
        tokens.update_before(normalized[0].iter().map(String::as_str));
        tokens.update_after(normalized[1].iter().map(String::as_str));
    } else {
        tokens.update_before(a.text.split_inclusive('\n'));
        tokens.update_after(b.text.split_inclusive('\n'));
    }
    c.check()?;
    let mut diff = Diff::compute(Algorithm::Histogram, &tokens);
    diff.postprocess_lines(&tokens);
    let mut edits = vec![];
    let mut inline = [vec![], vec![]];
    let mut budget = 128 * 1024;
    for h in diff.hunks() {
        c.check()?;
        let x = h.before.start as usize..h.before.end as usize;
        let y = h.after.start as usize..h.after.end as usize;
        if x.len().max(y.len()) <= 128 && budget > 0 {
            for (i, j) in x.clone().zip(y.clone()) {
                let (s, t) = (a.line(i), b.line(j));
                let cost = s.len() + t.len();
                if cost > 1024 || cost > budget {
                    continue;
                }
                budget -= cost;
                intraline(s, t, [a.offset(i), b.offset(j)], &mut inline)
            }
        }
        edits.push([x, y])
    }
    drop(tokens);
    Ok(Body::Text(Text {
        sources: arrays,
        added: diff.count_additions(),
        removed: diff.count_removals(),
        edits,
        inline,
    }))
}
fn intraline(a: &str, b: &str, base: [usize; 2], out: &mut [Vec<Range<usize>>; 2]) {
    let mut tokens = InternedInput::default();
    tokens.update_before(a.graphemes(true));
    tokens.update_after(b.graphemes(true));
    let d = Diff::compute(Algorithm::Myers, &tokens);
    let total = tokens.before.len() + tokens.after.len();
    if (d.count_additions() + d.count_removals()) as usize * 4 > total * 3 {
        return;
    }
    let offsets = |s: &str| {
        s.grapheme_indices(true)
            .map(|(i, _)| i)
            .chain([s.len()])
            .collect::<Vec<_>>()
    };
    let pos = [offsets(a), offsets(b)];
    for h in d.hunks() {
        for (side, r) in [h.before, h.after].into_iter().enumerate() {
            if !r.is_empty() {
                out[side].push(
                    base[side] + pos[side][r.start as usize]
                        ..base[side] + pos[side][r.end as usize],
                )
            }
        }
    }
}
