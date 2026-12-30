//! Positions refer to GitHub's unified patch, never to a local diff or a screen row.
use super::*;
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Anchor {
    pub path: String,
    pub right: bool,
    pub start: u32,
    pub end: u32,
    pub page: u16,
}
#[derive(Clone)]
pub struct Line {
    pub number: u32,
    pub old: u32,
    pub right: bool,
    pub text: String,
    hunk: usize,
}
#[derive(Deserialize)]
pub struct File {
    pub filename: String,
    pub previous_filename: Option<String>,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    pub patch: Option<String>,
}
fn range(value: &str, sign: char) -> Option<(u32, u32)> {
    let value = value.strip_prefix(sign)?;
    let (start, count) = value.split_once(',').unwrap_or((value, "1"));
    let start = start.parse::<u32>().ok()?;
    let count = count.parse::<u32>().ok()?;
    (start > 0 || count == 0).then_some((start, start.checked_add(count)?))
}
impl File {
    pub fn lines(&self) -> Option<Vec<Line>> {
        if self.filename.chars().any(char::is_control)
            || self.filename.is_empty()
            || self.filename.len() > 4096
        {
            return None;
        }
        let patch = self.patch.as_ref()?;
        if patch.len() > 256 * 1024 {
            return None;
        }
        let mut rows = Vec::new();
        let (mut a, mut b, mut ae, mut be, mut plus, mut minus, mut h) = (0, 0, 0, 0, 0, 0, 0);
        for text in patch.split_terminator('\n') {
            if rows.len() >= 4096 || text.len() > 4096 {
                return None;
            }
            let (number, right) = if let Some(header) = text.strip_prefix("@@ ") {
                if a != ae || b != be {
                    return None;
                }
                let (left, right) = header.split_once(" @@")?.0.split_once(' ')?;
                (a, ae) = range(left, '-')?;
                (b, be) = range(right, '+')?;
                h += 1;
                (0, false)
            } else {
                if h == 0 {
                    return None;
                }
                match text.as_bytes().first()? {
                    b'+' => {
                        plus += 1;
                        b = b.checked_add(1)?;
                        (b - 1, true)
                    }
                    b'-' => {
                        minus += 1;
                        a = a.checked_add(1)?;
                        (a - 1, false)
                    }
                    b' ' => {
                        a = a.checked_add(1)?;
                        b = b.checked_add(1)?;
                        (b - 1, true)
                    }
                    _ if text == "\\ No newline at end of file" => (0, false),
                    _ => return None,
                }
            };
            if a > ae || b > be {
                return None;
            }
            rows.push(Line {
                old: a.saturating_sub(1),
                number,
                right,
                text: clean(text, 4096),
                hunk: h,
            });
        }
        (h > 0 && a == ae && b == be && plus == self.additions && minus == self.deletions)
            .then_some(rows)
    }
    pub fn anchor(&self, page: u16, start: usize, end: usize) -> Option<Anchor> {
        self.selection(&self.lines()?, page, start, end)
    }
    pub fn selection(&self, rows: &[Line], page: u16, start: usize, end: usize) -> Option<Anchor> {
        let slice = rows.get(start..=end)?;
        let first = slice.first()?;
        let last = slice.last()?;
        if page == 0
            || slice.len() > 100
            || slice.iter().enumerate().any(|(i, r)| {
                r.number == 0
                    || r.hunk != first.hunk
                    || r.right != first.right
                    || Some(r.number) != first.number.checked_add(i as u32)
            })
        {
            return None;
        }
        Some(Anchor {
            page,
            path: self.filename.clone(),
            start: first.number,
            end: last.number,
            right: first.right,
        })
    }
    pub(super) fn accepts(&self, a: &Anchor) -> bool {
        self.filename == a.path
            && a.end >= a.start
            && a.end - a.start < 100
            && self.lines().is_some_and(|rows| {
                rows.iter()
                    .position(|r| r.number == a.start && r.right == a.right)
                    .and_then(|i| self.selection(&rows, a.page, i, i + (a.end - a.start) as usize))
                    .as_ref()
                    == Some(a)
            })
    }
}

/// Both layouts point to the same provider coordinates.
#[derive(Default)]
pub struct Patch {
    pub rows: Vec<Line>,
    pub split: Vec<[Option<usize>; 2]>,
}
impl Patch {
    pub fn prepare(file: &File) -> Self {
        let rows = file.lines().unwrap_or_default();
        let mut split = Vec::new();
        let mut i = 0;
        while i < rows.len() {
            let start = i;
            while i < rows.len() && rows[i].text.starts_with('-') {
                i += 1
            }
            let add = i;
            while i < rows.len() && rows[i].text.starts_with('+') {
                i += 1
            }
            if i == start {
                split.push([Some(i), Some(i)]);
                i += 1
            } else {
                for j in 0..(add - start).max(i - add) {
                    split.push([
                        (start + j < add).then_some(start + j),
                        (add + j < i).then_some(add + j),
                    ])
                }
            }
        }
        Self { rows, split }
    }
}
