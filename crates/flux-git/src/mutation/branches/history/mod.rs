//! Snapshot-scoped traversal. A cursor owns one supervised, backpressured Git walk.
use super::*;
use std::{
    collections::{BTreeSet, HashMap},
    io::{Seek, Write},
    process::Stdio,
};
mod analysis;
pub mod graph;
pub use analysis::*;
pub mod bisect;
mod objects;
pub use objects::*;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Head,
    Local,
    Branches,
    All,
    Tip(String),
    Tags(String),
}
#[derive(Default, Clone, Debug)]
pub struct Query {
    pub scope: Scope,
    pub first_parent: bool,
    pub merges: Option<bool>,
    pub author: String,
    pub message: String,
    pub content: Option<Content>,
    pub path: String,
    pub since: String,
    pub until: String,
    pub case_sensitive: bool,
}
impl Query {
    pub fn filtered(&self) -> bool {
        self.content.is_some()
            || self.merges.is_some()
            || [
                &self.author,
                &self.message,
                &self.path,
                &self.since,
                &self.until,
            ]
            .iter()
            .any(|v| !v.is_empty())
    }
}
pub struct Row {
    pub id: String,
    pub short: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub authored: String,
    pub committed: String,
    pub subject: String,
    pub graph: Option<graph::Node>,
}
pub struct Cursor {
    child: Option<Running>,
    pending: Vec<u8>,
    offset: usize,
    layout: Option<graph::Layout>,
    first: bool,
    cancel: Cancel,
}
pub struct Walk {
    pub catalog: Arc<Catalog>,
    pub decorations: HashMap<String, Vec<String>>,
    pub cursor: Cursor,
}
impl Catalog {
    pub fn jump(&self, key: &str, c: &Cancel) -> Result<String> {
        if key == "HEAD" {
            return self
                .snap
                .metadata
                .head
                .commit()
                .map(|h| h.id.0.clone())
                .ok_or(Issue::Missing);
        }
        if let Some(e) = self.get(key) {
            return Ok(e.tip.clone());
        }
        if !(4..=64).contains(&key.len()) || !key.bytes().all(|v| v.is_ascii_hexdigit()) {
            return Err(Issue::Missing);
        }
        let b = Backend::inspect(&self.snap, c)?;
        let out = b.run(&["rev-parse", &format!("--disambiguate={key}")], &[])?;
        let id = text(&out)?.trim();
        if !oid(id) {
            return Err(Issue::Missing);
        }
        self.resolve(&b, id)
    }
    pub fn walk(self: &Arc<Self>, q: &Query, c: &Cancel) -> Result<Walk> {
        let b = Backend::inspect(&self.snap, c)?;
        b.config()?;
        if b.loc.common_dir.join("info/grafts").try_exists()? {
            return Err(Issue::History);
        }
        let mut decorations = HashMap::<String, Vec<String>>::new();
        let mut tips = BTreeSet::new();
        if let Some(h) = self.snap.metadata.head.commit() {
            decorations
                .entry(h.id.0.clone())
                .or_default()
                .push("HEAD".into());
            if matches!(q.scope, Scope::Head | Scope::All) {
                tips.insert(h.id.0.clone());
            }
        }
        if let Scope::Tip(key) = &q.scope {
            tips.insert(self.jump(key, c)?);
        }
        let tag_filter = if let Scope::Tags(v) = &q.scope {
            v.to_lowercase()
        } else {
            String::new()
        };
        for e in self.entries() {
            c.check()?;
            if e.reference == "HEAD" {
                continue;
            }
            decorations
                .entry(e.tip.clone())
                .or_default()
                .push(e.reference.clone());
            if match q.scope {
                Scope::Local => e.local(),
                Scope::Branches => e.local() || e.remote(),
                Scope::All => true,
                Scope::Tags(_) => {
                    e.reference.starts_with("refs/tags/")
                        && e.name().to_lowercase().contains(&tag_filter)
                }
                _ => false,
            } {
                tips.insert(e.tip.clone());
            }
        }
        let mut cmd = b.cmd(&[
            "-c",
            "log.showSignature=false",
            "log",
            "--topo-order",
            "--no-show-signature",
            "--no-decorate",
            "--no-notes",
            "--no-patch",
            "--no-follow",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--no-use-mailmap",
            "--no-color",
            "--encoding=UTF-8",
            "--abbrev=10",
            "--format=%H%x00%h%x00%P%x00%an%x00%ae%x00%aI%x00%cI%x00%s",
            "--fixed-strings",
            "--stdin",
        ]);
        if let Some(content) = &q.content {
            content.configure(&mut cmd, &q.path, tips.len())?;
        }
        if q.first_parent {
            cmd.arg("--first-parent");
        }
        if !q.case_sensitive {
            cmd.arg("--regexp-ignore-case");
        }
        if let Some(m) = q.merges {
            cmd.arg(if m { "--merges" } else { "--no-merges" });
        }
        for (k, v) in [
            ("grep", &q.message),
            ("author", &q.author),
            ("since-as-filter", &q.since),
            ("until", &q.until),
        ] {
            if v.is_empty() {
                continue;
            }
            if v.len() > 1024 || v.contains(char::is_control) {
                return Err(Issue::History);
            }
            cmd.arg(format!("--{k}={v}"));
        }
        if q.path.len() > 4096 || q.path.contains('\0') {
            return Err(Issue::History);
        }
        cmd.arg("--");
        if !q.path.is_empty() && !matches!(q.content, Some(Content::Lines(..))) {
            crate::diff::endpoints::validate(q.path.as_ref())?;
            cmd.arg(&q.path);
        }
        let child = if tips.is_empty() {
            None
        } else {
            let mut f = tempfile::tempfile()?;
            for id in tips {
                if !oid(&id) {
                    return Err(Issue::History);
                }
                writeln!(f, "{id}")?;
            }
            f.rewind()?;
            cmd.stdin(Stdio::from(f));
            Some(Running::start(&mut cmd, Policy::Commit, c)?)
        };
        Ok(Walk {
            catalog: self.clone(),
            decorations,
            cursor: Cursor {
                child,
                pending: vec![],
                offset: 0,
                layout: (!q.filtered()).then(graph::Layout::default),
                first: q.first_parent,
                cancel: c.clone(),
            },
        })
    }
}
impl Cursor {
    pub fn more(&self) -> bool {
        self.child.is_some()
    }
    /// Return at most 256 children-before-parents records, preserving the frontier.
    /// An error terminates the cursor. Start a fresh walk to retry.
    pub fn page(&mut self, count: usize) -> Result<Vec<Row>> {
        let result = self.read(count.clamp(1, 256));
        if result.is_err() {
            self.child = None
        }
        result
    }
    fn read(&mut self, count: usize) -> Result<Vec<Row>> {
        let mut rows = Vec::new();
        if let Some(child) = &mut self.child {
            child.begin_page()
        }
        while let Some(child) = &mut self.child {
            self.cancel.check()?;
            let data = &self.pending[self.offset..];
            if let Some(n) = data.iter().position(|x| *x == 10) {
                let mut f = data[..n].split(|v| *v == 0);
                let mut next = || f.next().ok_or(Issue::History);
                let id = text(next()?)?.to_owned();
                let short = text(next()?)?.to_owned();
                let parents: Vec<String> = text(next()?)?
                    .split_whitespace()
                    .map(String::from)
                    .collect();
                if !oid(&id)
                    || short.len() < 10
                    || !id.starts_with(&short)
                    || parents.len() > 128
                    || !parents.iter().all(|p| oid(p))
                {
                    return Err(Issue::History);
                }
                let field = |x: &[u8]| String::from_utf8_lossy(x).chars().take(384).collect();
                let mut row = Row {
                    id,
                    short,
                    parents,
                    author: field(next()?),
                    email: field(next()?),
                    authored: field(next()?),
                    committed: field(next()?),
                    subject: field(next()?),
                    graph: None,
                };
                if f.next().is_some() {
                    return Err(Issue::History);
                }
                if let Some(g) = &mut self.layout {
                    let ps = &row.parents;
                    row.graph = Some(g.push(
                        &row.id,
                        if self.first {
                            &ps[..ps.len().min(1)]
                        } else {
                            ps
                        },
                    )?);
                }
                rows.push(row);
                self.offset += n + 1;
                if rows.len() == count {
                    break;
                }
            } else {
                if data.len() > 1024 * 1024 {
                    return Err(Issue::History);
                }
                let Some(chunk) = child.chunk()? else {
                    if !data.is_empty() {
                        return Err(Issue::History);
                    }
                    self.child = None;
                    break;
                };
                self.pending.drain(..self.offset);
                self.offset = 0;
                self.pending.extend(chunk);
            }
        }
        Ok(rows)
    }
}
