//! Bounded history filters and immutable line origins.
use super::*;
use crate::{diff::syntax, mutation::index};
use std::ops::Range;
#[derive(Clone, Debug)]
pub enum Content {
    Occurrences(String),
    ChangedLines(String),
    Lines(u32, u32),
}
impl Content {
    pub(super) fn configure(
        &self,
        cmd: &mut std::process::Command,
        path: &str,
        tips: usize,
    ) -> Result<()> {
        let pattern = match self {
            Self::Lines(a, b) => {
                if tips != 1
                    || *a == 0
                    || a > b
                    || b - a >= 10000
                    || path.is_empty()
                    || path.contains([':', '\n', '\0'])
                {
                    return Err(Issue::History);
                }
                crate::diff::endpoints::validate(path.as_ref())?;
                cmd.arg(format!("-L{a},{b}:{path}"));
                return Ok(());
            }
            Self::Occurrences(s) | Self::ChangedLines(s) => s,
        };
        if pattern.is_empty() || pattern.len() > 256 || pattern.contains(char::is_control) {
            return Err(Issue::History);
        }
        if matches!(self, Self::Occurrences(_)) {
            cmd.arg(format!("-S{pattern}"));
        } else {
            // Only literal substrings, even for -G which normally interprets an ERE.
            let mut arg = String::from("-G");
            for c in pattern.chars() {
                if r"\.^$|?*+()[]{}".contains(c) {
                    arg.push('\\')
                }
                arg.push(c)
            }
            cmd.arg(arg);
        }
        Ok(())
    }
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub whitespace: bool,
    pub moves: bool,
    pub copies: bool,
}
pub struct Attribution {
    pub commit: Option<String>,
    pub original: usize,
    pub author: String,
    pub time: i64,
    pub subject: String,
    pub path: String,
    pub previous: Option<(String, String)>,
    pub boundary: bool,
    pub range: Range<usize>,
}
pub struct Blame {
    pub id: String,
    pub path: String,
    pub working: bool,
    pub lines: Vec<Attribution>,
    pub source: String,
    pub spans: Vec<syntax::Span>,
    pub shallow: bool,
}
#[derive(Debug)]
pub struct Revision {
    pub id: String,
    pub path: String,
    pub previous: Option<String>,
    pub change: String,
    pub subject: String,
    pub author: String,
    pub date: String,
}
pub struct Lineage {
    pub rows: Vec<Revision>,
    pub truncated: bool,
}
fn inspect<'a>(a: &'a Catalog, id: &str, path: &str, c: &Cancel) -> Result<Backend<'a>> {
    if !oid(id) || path.is_empty() || path.len() > 4096 || path.contains(char::is_control) {
        return Err(Issue::Missing);
    }
    crate::diff::endpoints::validate(path.as_ref())?;
    let b = Backend::inspect(&a.snap, c)?.local_config();
    let cfg = b.config()?;
    if b.loc.common_dir.join("info/grafts").try_exists()?
        || cfg.keys().any(|k| {
            k.starts_with("filter.") || k == "blame.ignorerevsfile" || k.starts_with("mailmap.")
        })
    {
        return Err(Failure::Unsupported.into());
    }
    a.resolve(&b, id)?;
    Ok(b)
}
impl Catalog {
    pub fn blame(
        &self,
        id: &str,
        path: &str,
        working: bool,
        options: Options,
        c: &Cancel,
    ) -> Result<Blame> {
        let b = inspect(self, id, path, c)?;
        let listing = b.run(&["ls-tree", "-z", id, "--", path], &[])?;
        let (entry, name) = text(&listing)?
            .trim_end_matches('\0')
            .split_once('\t')
            .ok_or(Issue::Missing)?;
        let fields = entry.split_whitespace().collect::<Vec<_>>();
        let ["100644" | "100755", "blob", blob] = fields.as_slice() else {
            return Err(Failure::Unsupported.into());
        };
        if name != path || !oid(blob) {
            return Err(Issue::Missing);
        }
        let disk = || index::disk(b.loc, path.as_ref(), c);
        let data = if working {
            validate(&self.snap, c)?;
            if self.jump("HEAD", c)? != id {
                return Err(Failure::Stale.into());
            }
            let private = Backend::new(&self.snap, c)?;
            private.attrs(&[path.into()], true)?;
            let d = disk()?;
            if !matches!(d.mode, 0o100644 | 0o100755) {
                return Err(Failure::Unsupported.into());
            }
            d.bytes
        } else {
            let repo = crate::Repository::open(&b.loc.root, c)?;
            if repo.location() != b.loc {
                return Err(Failure::Stale.into());
            }
            objects::object(&repo.inner.to_thread_local(), blob, gix::object::Kind::Blob)?
        };
        if data.len() > 1024 * 1024 || data.contains(&0) {
            return Err(Failure::Unsupported.into());
        }
        let source = String::from_utf8(data).map_err(|_| Failure::Unsupported)?;
        if source.lines().count() > 20000 || source.lines().any(|l| l.len() > 8192) {
            return Err(Failure::OutputLimit.into());
        }
        let mut args = vec![
            "-c",
            "core.quotePath=false",
            "blame",
            "--line-porcelain",
            "--no-textconv",
            "--encoding=UTF-8",
        ];
        if options.whitespace {
            args.push("-w")
        }
        if options.moves {
            args.push("-M")
        }
        if options.copies {
            args.push("-C")
        }
        if working {
            args.extend(["--contents", "-"])
        } else {
            args.push(id)
        }
        args.extend(["--", path]);
        let raw = if source.is_empty() {
            vec![]
        } else {
            b.run(&args, if working { source.as_bytes() } else { &[] })?
        };
        if working {
            validate(&self.snap, c)?;
            if disk()?.bytes != source.as_bytes() {
                return Err(Failure::Stale.into());
            }
        }
        let mut records = text(&raw)?.split_terminator('\n');
        let mut lines = vec![];
        let mut offset = 0;
        for line in source.split_inclusive('\n') {
            c.check()?;
            let mut fields = records.next().ok_or(Issue::History)?.split_whitespace();
            let hash = fields.next().filter(|v| oid(v)).ok_or(Issue::History)?;
            let original = fields
                .next()
                .and_then(|v| v.parse().ok())
                .ok_or(Issue::History)?;
            if fields.next().and_then(|n| n.parse::<usize>().ok()) != Some(lines.len() + 1) {
                return Err(Issue::History);
            }
            let mut a = Attribution {
                commit: (!hash.bytes().all(|b| b == b'0')).then(|| hash.into()),
                original,
                author: String::new(),
                time: 0,
                subject: String::new(),
                path: String::new(),
                previous: None,
                boundary: false,
                range: offset..offset + line.trim_end_matches(['\n', '\r']).len(),
            };
            offset += line.len();
            loop {
                let field = records.next().ok_or(Issue::History)?;
                if let Some(content) = field.strip_prefix('\t') {
                    if content != line.strip_suffix('\n').unwrap_or(line) {
                        return Err(Issue::History);
                    }
                    break;
                }
                let (key, value) = field.split_once(' ').unwrap_or((field, ""));
                match key {
                    "author" => a.author = value.chars().take(128).collect(),
                    "author-time" => a.time = value.parse().map_err(|_| Issue::History)?,
                    "summary" => a.subject = value.chars().take(384).collect(),
                    "filename" => {
                        if value.starts_with('"') {
                            return Err(Failure::Unsupported.into());
                        }
                        a.path = value.into()
                    }
                    "previous" => {
                        if let Some((id, path)) = value.split_once(' ')
                            && oid(id)
                            && !path.starts_with('"')
                        {
                            a.previous = Some((id.into(), path.into()))
                        }
                    }
                    "boundary" => a.boundary = true,
                    _ => {}
                }
            }
            if a.path.is_empty() {
                return Err(Issue::History);
            }
            lines.push(a)
        }
        if records.next().is_some() {
            return Err(Issue::History);
        }
        let spans = syntax::highlight(path.as_ref(), &source, c)?;
        Ok(Blame {
            id: id.into(),
            path: path.into(),
            working,
            lines,
            source,
            spans,
            shallow: b.loc.common_dir.join("shallow").try_exists()?,
        })
    }
    /// One starting tip and one path. Git --follow is a heuristic across renames.
    pub fn lineage(&self, id: &str, path: &str, c: &Cancel) -> Result<Lineage> {
        let b = inspect(self, id, path, c)?;
        let data = b.run(
            &[
                "-c",
                "log.showSignature=false",
                "log",
                "--no-notes",
                "--no-ext-diff",
                "--no-textconv",
                "--no-show-signature",
                "--follow",
                "-M50%",
                "-l256",
                "--max-count=257",
                "--name-status",
                "-z",
                "--format=%x00%H%x00%an%x00%aI%x00%s",
                id,
                "--",
                path,
            ],
            &[],
        )?;
        let mut tokens = text(&data)?.split_terminator('\0');
        let mut rows = vec![];
        while let Some(start) = tokens.next() {
            c.check()?;
            if !start.is_empty() {
                return Err(Issue::History);
            }
            let mut next = || tokens.next().ok_or(Issue::History);
            let id = next()?;
            if !oid(id) {
                return Err(Issue::History);
            }
            let author = next()?.chars().take(128).collect();
            let date = next()?.to_owned();
            let subject = next()?.chars().take(384).collect();
            let change = next()?.trim_start();
            let previous = if change.starts_with('R') || change.starts_with('C') {
                Some(next()?.to_owned())
            } else {
                None
            };
            let path = next()?.to_owned();
            rows.push(Revision {
                id: id.into(),
                path,
                previous,
                change: change.into(),
                subject,
                author,
                date,
            });
        }
        let truncated = rows.len() > 256 || b.loc.common_dir.join("shallow").try_exists()?;
        rows.truncate(256);
        Ok(Lineage { rows, truncated })
    }
}

/// Owned by a single investigation, discarded on close. No working content is retained.
#[derive(Default)]
pub struct BlameCache {
    rows: std::collections::VecDeque<(Options, Arc<Blame>)>,
    owner: Option<Arc<Catalog>>,
}
impl BlameCache {
    pub fn get(
        &mut self,
        cat: Arc<Catalog>,
        id: &str,
        path: &str,
        opts: Options,
        c: &Cancel,
    ) -> Result<Arc<Blame>> {
        c.check()?;
        if !self.owner.as_ref().is_some_and(|a| Arc::ptr_eq(a, &cat)) {
            self.rows.clear();
            self.owner = Some(cat.clone());
        }
        if let Some((_, v)) = self
            .rows
            .iter()
            .find(|(o, v)| *o == opts && v.id == id && v.path == path)
        {
            return Ok(v.clone());
        }
        let value = Arc::new(cat.blame(id, path, false, opts, c)?);
        if !value.shallow && value.lines.len() <= 4096 && value.source.len() <= 192 * 1024 {
            if self.rows.len() == 3 {
                self.rows.pop_front();
            }
            self.rows.push_back((opts, value.clone()))
        }
        Ok(value)
    }
}
