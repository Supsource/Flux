use super::*;
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Projection {
    pub split: bool,
    pub cols: usize,
    pub context: usize,
    pub gaps: HashSet<usize>,
    pub query: String,
    pub exact: bool,
}
pub(super) struct Hit {
    pub row: usize,
    pub side: usize,
    pub range: Range<usize>,
}
pub(super) struct Visual {
    pub row: Row,
    pub parts: [Option<Range<usize>>; 2],
    pub first: bool,
}
#[derive(Default)]
pub(super) struct Layout {
    pub rows: Vec<Visual>,
    pub hunks: Vec<usize>,
    pub hits: Vec<Hit>,
    pub split: bool,
    pub truncated: bool,
    pub width: usize,
}
pub(super) fn content(s: &str) -> &str {
    s.strip_suffix("\r\n")
        .or_else(|| s.strip_suffix('\n'))
        .unwrap_or(s)
}
fn chunks(s: &str, base: usize, cols: usize, width: &mut usize) -> Vec<Range<usize>> {
    let mut parts = vec![];
    if s.is_ascii() && !s.as_bytes().iter().any(|b| b.is_ascii_control()) {
        *width = (*width).max(s.len().min(cols));
        if s.is_empty() {
            parts.push(base..base)
        }
        for i in (0..s.len()).step_by(cols) {
            parts.push(base + i..base + i.saturating_add(cols).min(s.len()))
        }
        return parts;
    }
    let mut start = 0;
    let mut n = 0;
    for (i, c) in s.grapheme_indices(true) {
        let k = if c == "\t" {
            4
        } else if c.is_ascii() {
            1
        } else {
            2
        };
        if n + k > cols {
            parts.push(base + start..base + i);
            start = i;
            n = 0
        }
        n += k;
        *width = (*width).max(n);
    }
    parts.push(base + start..base + s.len());
    parts
}
impl Projection {
    pub fn build(mut self, t: &diff::Text, c: &Cancel) -> flux_git::Result<Layout> {
        let mut l = Layout {
            split: self.split,
            ..Default::default()
        };
        if !self.exact {
            self.query.make_ascii_lowercase()
        }
        for row in t.rows(self.split, self.context, &self.gaps) {
            c.check()?;
            if l.rows.len() >= 200_000 {
                l.truncated = true;
                break;
            }
            let mut slices = [vec![], vec![]];
            if let Row::Header(_) = row {
                l.hunks.push(l.rows.len())
            }
            if let Row::Line(line) = row {
                for (side, num) in line.number.iter().enumerate() {
                    let Some(i) = *num else { continue };
                    if !self.split && side == 0 && line.number[1].is_some() {
                        continue;
                    }
                    let src = &t.sources[side];
                    let s = content(src.line(i));
                    let base = src.offset(i);
                    let parts = chunks(s, base, self.cols, &mut l.width);
                    if !self.query.is_empty() && l.hits.len() < 10000 {
                        let folded;
                        let hay = if self.exact {
                            s
                        } else {
                            folded = s.to_ascii_lowercase();
                            &folded
                        };
                        for (at, m) in hay.match_indices(&self.query).take(10000 - l.hits.len()) {
                            let pos = base + at;
                            let row = l.rows.len() + parts.partition_point(|p| p.end <= pos);
                            l.hits.push(Hit {
                                side,
                                row,
                                range: pos..pos + m.len(),
                            });
                        }
                    }
                    slices[side] = parts;
                }
            }
            for j in 0..slices[0].len().max(slices[1].len()).max(1) {
                l.rows.push(Visual {
                    row,
                    parts: std::array::from_fn(|side| slices[side].get(j).cloned()),
                    first: j == 0,
                })
            }
        }
        l.hits.sort_by_key(|h| h.row);
        Ok(l)
    }
}
pub(super) fn export(
    t: &diff::Text,
    context: usize,
    gaps: &HashSet<usize>,
    hunk: Option<usize>,
) -> String {
    let mut n = 0;
    let mut out = String::new();
    for row in t.rows(false, context, gaps) {
        if matches!(row, Row::Header(_)) {
            n += 1
        }
        if hunk.is_some_and(|i| i + 1 != n) {
            continue;
        }
        match row {
            Row::Header(h) => {
                out.push_str(&h.label());
                out.push('\n')
            }
            Row::Gap { len, .. } => {
                if hunk.is_none() {
                    out.push_str(&format!("… {len} lines folded …\n"))
                }
            }
            Row::Line(l) => {
                let side = usize::from(l.number[1].is_some());
                if let Some(i) = l.number[side] {
                    let line = t.sources[side].line(i);
                    out.push(match l.kind {
                        diff::Kind::Context => ' ',
                        diff::Kind::Removed => '-',
                        _ => '+',
                    });
                    out.push_str(line);
                    if !line.ends_with('\n') {
                        out.push_str("\n\\ No newline at end of file\n")
                    }
                }
            }
        }
    }
    out
}
