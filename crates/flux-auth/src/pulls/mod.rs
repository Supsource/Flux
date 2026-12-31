//! Explicit account and repository scoped GitHub.com review operations.
use super::*;
use serde_json::{Value, json};
mod patch;
pub use patch::*;
pub mod stacks;
mod writes;
pub use writes::*;
#[derive(Clone)]
pub struct Project {
    pub account: u64,
    pub repository: u64,
    pub name: String,
}
#[derive(Deserialize, Clone)]
pub struct Actor {
    pub id: u64,
    pub login: String,
}
#[derive(Deserialize, Clone)]
pub struct Origin {
    pub id: u64,
    pub full_name: String,
}
#[derive(Deserialize, Clone)]
pub struct Tip {
    pub sha: String,
    #[serde(rename = "ref")]
    pub branch: String,
    pub repo: Option<Origin>,
}
#[derive(Deserialize, Clone)]
pub struct Pull {
    pub id: u64,
    pub number: u64,
    pub title: String,
    pub body: Option<String>,
    pub user: Option<Actor>,
    pub state: String,
    pub draft: Option<bool>,
    pub merged_at: Option<String>,
    pub mergeable: Option<bool>,
    pub mergeable_state: Option<String>,
    pub merge_commit_sha: Option<String>,
    pub base: Tip,
    pub head: Tip,
    pub changed_files: Option<u32>,
    pub commits: Option<u32>,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Revision {
    pub repository: u64,
    pub number: u64,
    pub id: u64,
    pub base: String,
    pub head: String,
    pub source: Option<u64>,
    pub target: String,
    pub branch: String,
}
impl Pull {
    pub fn revision(&self) -> Revision {
        Revision {
            repository: self.base.repo.as_ref().map_or(0, |v| v.id),
            number: self.number,
            id: self.id,
            base: self.base.sha.clone(),
            head: self.head.sha.clone(),
            source: self.head.repo.as_ref().map(|r| r.id),
            target: self.base.branch.clone(),
            branch: self.head.branch.clone(),
        }
    }
    pub fn status(&self) -> &'static str {
        if self.merged_at.is_some() {
            "Merged"
        } else if self.state == "closed" {
            "Closed"
        } else if self.draft == Some(true) {
            "Draft"
        } else {
            "Open"
        }
    }
    fn validate(&self, p: &Project) -> Result<()> {
        if self.id == 0
            || self.number == 0
            || !oid(&self.head.sha)
            || !oid(&self.base.sha)
            || !self
                .base
                .repo
                .as_ref()
                .is_some_and(|r| r.id == p.repository && p.name.eq_ignore_ascii_case(&r.full_name))
        {
            return Err(Error::Mismatch);
        }
        Ok(())
    }
}
pub(crate) fn oid(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn clean(s: &str, n: usize) -> String {
    s.chars()
        .take(n)
        .map(|c| {
            if (c.is_control() && c != '\n' && c != '\t')
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            {
                '�'
            } else {
                c
            }
        })
        .collect()
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Overview,
    Conversation,
    Reviews,
    Threads,
    Commits,
    Files,
    Checks,
    Statuses,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Open,
    Closed,
    All,
}
#[derive(Clone)]
pub enum Query {
    List(Filter, u16),
    Detail(u64, Option<Revision>, Section, u16),
    Save(Revision, Draft),
    Delete(Revision),
    Send(Revision, Intent, String, Option<Anchor>),
    Prepare(String, String, String, String),
    Create(NewPull),
}
pub enum Content {
    List(Vec<Pull>),
    Detail(Box<Pull>, Section, Vec<Item>, Vec<File>),
    Prepared(NewPull),
    Confirmed(u64),
}
pub struct Response {
    pub merge_enabled: bool,
    pub patches: Vec<std::sync::Arc<Patch>>,
    pub content: Content,
    pub next: bool,
    pub saved: Option<Draft>,
}
#[derive(Deserialize)]
pub struct Item {
    pub id: Option<u64>,
    pub user: Option<Actor>,
    pub body: Option<String>,
    pub state: Option<String>,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub side: Option<String>,
    pub start_line: Option<u32>,
    pub in_reply_to_id: Option<u64>,
    pub commit_id: Option<String>,
    pub sha: Option<String>,
    pub commit: Option<Message>,
    pub name: Option<String>,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub context: Option<String>,
}
#[derive(Deserialize)]
pub struct Message {
    pub message: String,
}
pub(super) struct Call<'a> {
    pub path: String,
    pub payload: Option<(Verb, Value)>,
    pub info: &'a mut PageInfo,
}
#[derive(Clone, Copy)]
pub(super) enum Verb {
    Post,
    Patch,
    Put,
    Graph,
    Rerun,
    CancelRun,
    GenerateNotes,
}
pub(crate) struct Session<'a> {
    pub(crate) service: &'a Service,
    pub(crate) token: &'a str,
    pub(crate) project: &'a Project,
    pub(crate) c: &'a Cancel,
}
impl Session<'_> {
    pub(crate) fn call<T: serde::de::DeserializeOwned>(
        &self,
        path: String,
        payload: Option<(Verb, Value)>,
        info: &mut PageInfo,
    ) -> Result<T> {
        check(self.c)?;
        let path = if matches!(payload, Some((Verb::Graph, _))) {
            "graphql".to_owned()
        } else {
            format!("repos/{}/{}", self.project.name, path)
        };
        let bytes = self.service.http.send(Request::Pull(
            self.token,
            Call {
                path,
                payload,
                info,
            },
        ))?;
        decode(&bytes)
    }
    pub(crate) fn get<T: serde::de::DeserializeOwned>(&self, path: String) -> Result<T> {
        self.call(path, None, &mut PageInfo::default())
    }
    fn detail(&self, n: u64, expected: Option<&Revision>) -> Result<Pull> {
        let pull: Pull = self.get(format!("pulls/{n}"))?;
        pull.validate(self.project)?;
        if pull.number != n || expected.is_some_and(|r| *r != pull.revision()) {
            return Err(Error::Changed);
        }
        Ok(pull)
    }
    fn files(&self, n: u64, page: u16, info: &mut PageInfo) -> Result<Vec<File>> {
        let rows: Vec<File> = self.call(
            format!("pulls/{n}/files?per_page=20&page={page}"),
            None,
            info,
        )?;
        if rows.len() > 20 {
            return Err(Error::Response);
        }
        Ok(rows)
    }
}
impl Service {
    pub fn pull(&self, p: &Project, q: Query, c: &Cancel) -> Result<Response> {
        let _guard = WRITER.try_lock().map_err(|_| Error::Busy)?;
        let mut accounts = load(&self.path)?;
        check(c)?;
        if !accounts.users.contains_key(&p.account) {
            return Err(Error::Missing);
        }
        if matches!(q, Query::Save(..) | Query::Delete(..)) {
            let local = Session {
                service: self,
                project: p,
                token: "",
                c,
            };
            let (revision, draft) = match &q {
                Query::Save(r, d) => (r, Some(d)),
                Query::Delete(r) => (r, None),
                _ => return Err(Error::Response),
            };
            local.save(revision, draft)?;
            return Ok(Response {
                merge_enabled: false,
                content: Content::Confirmed(revision.number),
                next: false,
                patches: vec![],
                saved: local.load_draft(revision)?,
            });
        }
        let grant = self.verify(&mut accounts, Some(p.account), None, c)?;
        check(c)?;
        let repo = self.lookup(&grant.access_token, &p.name, Some(p.repository))?;
        let session = Session {
            service: self,
            project: p,
            token: &grant.access_token,
            c,
        };
        let mut info = PageInfo::default();
        let mut saved = None;
        let content = match q {
            Query::List(filter, page) => {
                if page == 0 {
                    return Err(Error::Response);
                }
                let state = match filter {
                    Filter::Open => "open",
                    Filter::Closed => "closed",
                    Filter::All => "all",
                };
                let rows: Vec<Pull> = session.call(
                    format!(
                        "pulls?state={state}&sort=updated&direction=desc&per_page=20&page={page}"
                    ),
                    None,
                    &mut info,
                )?;
                let mut seen = std::collections::HashSet::new();
                if rows.len() > 20 {
                    return Err(Error::Response);
                }
                for r in &rows {
                    r.validate(p)?;
                    if !seen.insert(r.id) {
                        return Err(Error::Response);
                    }
                }
                Content::List(rows)
            }
            Query::Detail(n, expected, section, page) => {
                if page == 0 || n == 0 {
                    return Err(Error::Response);
                }
                let pull = session.detail(n, expected.as_ref())?;
                let rev = pull.revision();
                let mut files = vec![];
                let mut items = vec![];
                let sha = &rev.head;
                let path = match section {
                    Section::Overview => None,
                    Section::Files => {
                        files = session.files(n, page, &mut info)?;
                        None
                    }
                    Section::Conversation => Some(format!("issues/{n}/comments")),
                    Section::Threads => Some(format!("pulls/{n}/comments")),
                    Section::Commits => Some(format!("pulls/{n}/commits")),
                    Section::Reviews => Some(format!("pulls/{n}/reviews")),
                    Section::Checks => Some(format!("commits/{sha}/check-runs")),
                    Section::Statuses => Some(format!("commits/{sha}/statuses")),
                };
                if let Some(path) = path {
                    let value: Value =
                        session.call(format!("{path}?per_page=20&page={page}"), None, &mut info)?;
                    items = serde_json::from_value(if section == Section::Checks {
                        value.get("check_runs").cloned().ok_or(Error::Response)?
                    } else {
                        value
                    })
                    .map_err(|_| Error::Response)?;
                    if section == Section::Threads {
                        items.sort_by_key(|i: &Item| {
                            (i.in_reply_to_id.or(i.id), i.in_reply_to_id.is_some())
                        });
                    }
                    if items.len() > 20 {
                        return Err(Error::Response);
                    }
                }
                if section != Section::Overview {
                    session.detail(n, Some(&rev))?;
                }
                saved = session.load_draft(&rev)?;
                Content::Detail(Box::new(pull), section, items, files)
            }
            Query::Save(..) | Query::Delete(..) => return Err(Error::Response),
            Query::Send(r, intent, body, anchor) => {
                session.send(&repo, &r, intent, body, anchor)?;
                Content::Confirmed(r.number)
            }
            Query::Prepare(base, head, title, body) => {
                Content::Prepared(session.prepare(base, head, title, body)?)
            }
            Query::Create(plan) => Content::Confirmed(session.create(plan)?),
        };
        check(c)?;
        let merge_enabled = matches!(&content, Content::Detail(p,..) if can_merge(&repo,p));
        let mut patches = vec![];
        if let Content::Detail(_, _, _, files) = &content {
            for file in files {
                check(c)?;
                patches.push(std::sync::Arc::new(Patch::prepare(file)))
            }
        }
        Ok(Response {
            patches,
            merge_enabled,
            content,
            next: info.next,
            saved,
        })
    }
}
#[cfg(test)]
mod tests;
