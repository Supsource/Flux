use super::*;
use crate::process::{Policy, Running};
use std::ops::Range;
pub(in crate::mutation) fn supported(data: &[u8]) -> bool {
    data.len() <= 65536
        && !data.contains(&0)
        && !data.contains(&13)
        && std::str::from_utf8(data).is_ok()
        && data.split(|v| *v == 10).count() <= 1024
}
#[derive(Clone, Copy)]
pub enum Choice {
    Current,
    Incoming,
    Both,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Region {
    pub range: Range<usize>,
    pub current: String,
    pub incoming: String,
    original: String,
    pub lines: [Option<Range<usize>>; 3],
}
impl Region {
    pub fn locate(&self, text: &str) -> Option<Range<usize>> {
        let mut hits = text.match_indices(&self.original);
        let (start, _) = hits.next()?;
        (hits.next().is_none() && (start == 0 || text[..start].ends_with('\n')))
            .then_some(start..start + self.original.len())
    }
    /// Match the entire reviewed block. Never relocate an ambiguous manual edit.
    pub fn apply(&self, draft: &str, choice: Choice) -> Result<String> {
        let range = self.locate(draft).ok_or(Failure::Stale)?;
        let mut out = draft.to_owned();
        let both;
        let replacement = match choice {
            Choice::Current => &self.current,
            Choice::Incoming => &self.incoming,
            Choice::Both => {
                both = format!("{}{}", self.current, self.incoming);
                &both
            }
        };
        out.replace_range(range, replacement);
        if !supported(out.as_bytes()) {
            return Err(Failure::OutputLimit);
        }
        Ok(out)
    }
}
pub fn markers(text: &str) -> bool {
    text.lines().any(|l| {
        ["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
            .iter()
            .any(|m| l.starts_with(m))
    })
}
pub(in crate::mutation) fn blocks(text: &str) -> Vec<Region> {
    let mut out = vec![];
    let mut start = 0;
    let mut left = 0;
    let mut middle = None;
    let mut base = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let n = offset;
        offset += line.len();
        if line.starts_with("<<<<<<< ") {
            if left != 0 {
                return vec![];
            }
            start = n;
            left = offset
        } else if line.starts_with("||||||| ") && left != 0 {
            base = Some(n)
        } else if line.trim_end() == "=======" && left != 0 {
            if middle.is_some() {
                return vec![];
            }
            middle = Some((n, offset))
        } else if line.starts_with(">>>>>>> ") && left != 0 {
            let Some((divider, right)) = middle.take() else {
                return vec![];
            };
            let end = base.take().unwrap_or(divider);
            if end > divider {
                return vec![];
            }
            out.push(Region {
                range: start..offset,
                lines: Default::default(),
                current: text[left..end].into(),
                incoming: text[right..n].into(),
                original: text[start..offset].into(),
            });
            left = 0
        }
    }
    out
}
pub(super) fn compare(doc: &Document, c: &Cancel) -> Result<Vec<Region>> {
    let [base, Some(left), Some(right)] = &doc.sources else {
        return Ok(vec![]);
    };
    if doc.sources.iter().flatten().any(|v| {
        !v.is_empty() && !v.ends_with(b"\n") || markers(std::str::from_utf8(v).unwrap_or(""))
    }) {
        return Ok(vec![]);
    }
    let b = Backend::inspect(&doc.workspace.snap, c)?;
    let (bytes, conflicted) = merge_text(&b, base.as_deref().unwrap_or_default(), left, right, c)?;
    if !conflicted {
        return Ok(vec![]);
    }
    let verified = blocks(std::str::from_utf8(&bytes).map_err(|_| Failure::Unsupported)?);
    let mut actual =
        blocks(std::str::from_utf8(&doc.disk.bytes).map_err(|_| Failure::Unsupported)?);
    actual.retain(|a| {
        verified
            .iter()
            .any(|v| v.current == a.current && v.incoming == a.incoming)
    });
    if actual.len() > 128 {
        return Ok(vec![]);
    }
    for region in &mut actual {
        c.check()?;
        for (n, part) in [(1, &region.current), (2, &region.incoming)] {
            let text = std::str::from_utf8(doc.source(n).ok_or(Failure::Git)?)
                .map_err(|_| Failure::Unsupported)?;
            let mut hits = text.match_indices(part);
            if !part.is_empty()
                && let Some((pos, _)) = hits.next()
                && hits.next().is_none()
                && (pos == 0 || text[..pos].ends_with('\n'))
            {
                let start = text[..pos].lines().count();
                region.lines[n] = Some(start..start + part.lines().count())
            }
        }
    }
    Ok(actual)
}

pub(in crate::mutation) fn merge_text(
    b: &Backend,
    base: &[u8],
    left: &[u8],
    right: &[u8],
    c: &Cancel,
) -> Result<(Vec<u8>, bool)> {
    let parent = b.index.parent().ok_or(Failure::Unsupported)?;
    for (name, bytes) in [("current", left), ("base", base), ("incoming", right)] {
        fs::write(parent.join(name), bytes)?
    }
    let mut cmd = b.cmd(&["merge-file", "-p", "--", "current", "base", "incoming"]);
    cmd.current_dir(parent)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env(
            "GIT_CEILING_DIRECTORIES",
            parent.parent().ok_or(Failure::Unsupported)?,
        );
    let (status, bytes) = Running::start(&mut cmd, Policy::Commit, c)?.transfer(|| {});
    match status {
        Ok(()) => return Ok((bytes, false)),
        Err(Error::Command(Some(1..=127))) => (),
        Err(e) => return Err(e.into()),
    }
    Ok((bytes, true))
}
