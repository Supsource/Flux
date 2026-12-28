use super::*;
use crate::diff::{Body, Comparison, ComparisonResult, Kind, Request, Row, Text};

/// Zero-based (old/new side, source line). Independent of visual wrapping.
pub type Lines = std::collections::BTreeSet<(usize, usize)>;
pub struct Partial {
    s: Arc<Snapshot>,
    request: Request,
    original: [String; 2],
    modes: [Option<u32>; 2],
    mode: u32,
    output: Option<Vec<u8>>,
}
fn splice(t: &Text, lines: &Lines, stage: bool) -> Result<Vec<u8>> {
    let mut seen = 0;
    let mut out = vec![];
    for row in t.rows(true, usize::MAX, &HashSet::new()) {
        let Row::Line(l) = row else { continue };
        for side in 0..2 {
            let Some(i) = l.number[side] else { continue };
            if l.kind == Kind::Context && side == 0 {
                continue;
            }
            if l.kind != Kind::Context {
                let selected = lines.contains(&(side, i));
                seen += usize::from(selected);
                if (side == 1) != (stage == selected) {
                    continue;
                }
            }
            if !out.is_empty() && out.last() != Some(&10) {
                return Err(Failure::Selection);
            }
            out.extend_from_slice(t.sources[side].line(i).as_bytes());
        }
    }
    if seen == 0 || seen != lines.len() {
        return Err(Failure::Selection);
    }
    Ok(out)
}
impl Partial {
    pub fn prepare(
        s: Arc<Snapshot>,
        shown: &ComparisonResult,
        lines: Lines,
        c: &Cancel,
    ) -> Result<Self> {
        let request = shown.request.clone();
        if request.ignore_space || request.comparison == Comparison::Combined {
            return Err(Failure::Selection);
        }
        let r = validate(&s, c)?;
        let actual = r.compare(&s, request.clone(), c)?;
        let (Body::Text(t), Body::Text(view)) = (&actual.body, &shown.body) else {
            return Err(Failure::Selection);
        };
        if (0..2).any(|i| {
            view.sources[i].text != t.sources[i].text || actual.files[i].mode != shown.files[i].mode
        }) {
            return Err(Failure::Stale);
        }
        let [a, b] = &actual.files;
        if a.path != b.path
            || a.mode.zip(b.mode).is_some_and(|(x, y)| x != y)
            || t.sources.iter().any(|s| s.lfs)
        {
            return Err(Failure::Selection);
        }
        let mode = a.mode.or(b.mode).ok_or(Failure::Selection)?;
        if !matches!(mode, 0o100644 | 0o100755) {
            return Err(Failure::Selection);
        }
        let stage = request.comparison == Comparison::Unstaged;
        let bytes = splice(t, &lines, stage)?;
        let dest = if stage { b } else { a };
        let output = if bytes.is_empty() && dest.mode.is_none() {
            None
        } else {
            Some(bytes)
        };
        let original = std::array::from_fn(|i| t.sources[i].text.clone());
        Ok(Self {
            s,
            request,
            original,
            modes: [a.mode, b.mode],
            mode,
            output,
        })
    }
    pub fn execute(self, c: &Cancel) -> Receipt {
        transact(&self.s, c, |r, lock| {
            let b = Backend::new(&self.s, c)?;
            let path = &self.request.path;
            let policy = b.config()?;
            b.check_index_hooks(&policy)?;
            b.attributes(std::slice::from_ref(path), true, &policy)?;
            let name = backend::raw(path)?;
            if self.request.comparison == Comparison::Unstaged && self.original[0].is_empty() {
                let known = b.run(
                    &[
                        "ls-files",
                        "-z",
                        "--cached",
                        "--others",
                        "--exclude-standard",
                    ],
                    &[],
                )?;
                if !known.split(|v| *v == 0).any(|v| v == name) {
                    return Err(Failure::Stale);
                }
            }
            let value = if let Some(bytes) = &self.output {
                let g = r.inner.to_thread_local();
                Some((
                    self.mode,
                    g.write_blob(bytes).map_err(|_| Failure::Git)?.to_string(),
                ))
            } else {
                None
            };
            let bytes = index::updated(
                &b,
                [(name, value)].into(),
                r.inner.to_thread_local().object_hash(),
            )?;
            lock.publish(&self.s, c, &bytes, || {
                let current = b.config()?;
                if current != policy {
                    return Err(Failure::Stale);
                }
                b.check_index_hooks(&current)?;
                b.attributes(std::slice::from_ref(&self.request.path), true, &current)?;
                let d = r.compare(&self.s, self.request, c)?;
                let Body::Text(t) = d.body else {
                    return Err(Failure::Stale);
                };
                if (0..2).any(|i| {
                    t.sources[i].text != self.original[i] || d.files[i].mode != self.modes[i]
                }) {
                    return Err(Failure::Stale);
                }
                Ok(())
            })?;
            Ok(Effect::Index)
        })
    }
}
