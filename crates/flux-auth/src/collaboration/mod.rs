//! Worker-only collaboration requests bound to a verified GitHub project.
use super::*;
use crate::pulls::{Project, Session, Verb};
use serde_json::{Value, json};
mod discussions;
mod issues;
mod local;
pub use local::Archive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Issue,
    Discussion,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Open,
    Closed,
    All,
    Assigned,
    Created,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Identity {
    pub kind: Kind,
    pub repository: u64,
    pub number: u64,
    pub node: String,
    pub updated: String,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub updated: String,
    pub parent: Option<String>,
    pub answer: bool,
    pub mark: bool,
    pub unmark: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Topic {
    pub key: Identity,
    pub title: String,
    pub body: String,
    pub author: String,
    pub closed: bool,
    pub locked: bool,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub milestone: Option<String>,
    #[serde(default)]
    pub milestone_number: Option<u64>,
    #[serde(default)]
    pub created: Option<String>,
    pub category: Option<String>,
    pub comments: Vec<Comment>,
    pub partial: bool,
}
impl Topic {
    pub fn matches(&self, q: &str) -> bool {
        q.split_whitespace().all(|word| {
            if let Some(v) = word.strip_prefix("author:") {
                return self.author.eq_ignore_ascii_case(v);
            }
            if let Some(v) = word.strip_prefix("updated:") {
                return self.key.updated.starts_with(v);
            }
            if let Some(v) = word.strip_prefix("created:") {
                return self
                    .created
                    .as_ref()
                    .is_some_and(|date| date.starts_with(v));
            }
            if let Some(v) = word.strip_prefix("milestone:") {
                return self
                    .milestone
                    .as_ref()
                    .is_some_and(|m| m.eq_ignore_ascii_case(v))
                    || v.parse::<u64>()
                        .is_ok_and(|n| self.milestone_number == Some(n));
            }
            if let Some(v) = word.strip_prefix("label:") {
                return self.labels.iter().any(|s| s.eq_ignore_ascii_case(v));
            }
            if let Some(v) = word.strip_prefix("assignee:") {
                return self.assignees.iter().any(|s| s.eq_ignore_ascii_case(v));
            }
            if let Some(v) = word.strip_prefix("category:") {
                return self
                    .category
                    .as_ref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(v));
            }
            self.author.to_lowercase().contains(word)
                || self.title.to_lowercase().contains(word)
                || format!("#{}", self.key.number) == word
        })
    }
    pub fn suggestion(&self) -> String {
        let slug = self
            .title
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|v| !v.is_empty())
            .take(6)
            .collect::<Vec<_>>()
            .join("-")
            .to_ascii_lowercase();
        format!(
            "issue-{}-{}",
            self.key.number,
            if slug.is_empty() {
                "work"
            } else {
                &slug[..slug.len().min(48)]
            }
        )
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    New,
    Edit,
    Comment,
    Reply(String),
    Answer(String, bool),
    State(bool),
    Labels,
    Assignees,
    Milestone,
    EditComment(String, String),
}
impl Operation {
    pub fn label(&self) -> &'static str {
        match self {
            Self::New => "Create",
            Self::Edit => "Save edits",
            Self::Comment => "Post comment",
            Self::Reply(_) => "Post reply",
            Self::Answer(_, true) => "Accept answer",
            Self::Answer(_, false) => "Remove answer",
            Self::State(true) => "Close issue",
            Self::State(false) => "Reopen issue",
            Self::Labels => "Replace labels",
            Self::Assignees => "Replace assignees",
            Self::Milestone => "Set milestone",
            Self::EditComment(..) => "Edit comment",
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub kind: Kind,
    pub target: Option<Identity>,
    pub op: Operation,
    pub title: String,
    pub body: String,
    pub category: Option<String>,
}
impl Draft {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            target: None,
            op: Operation::New,
            title: String::new(),
            body: String::new(),
            category: None,
        }
    }
    pub fn validate(&self, p: &Project) -> Result<()> {
        if self.title.len() > 256
            || self.body.len() > 32000
            || self.title.chars().any(char::is_control)
            || self.body.contains('\0')
        {
            return Err(Error::Response);
        }
        match &self.target {
            None if self.op == Operation::New => (),
            Some(k)
                if k.kind == self.kind
                    && k.repository == p.repository
                    && k.number > 0
                    && !k.node.is_empty()
                    && self.op != Operation::New => {}
            _ => return Err(Error::Mismatch),
        }
        Ok(())
    }
}
#[derive(Clone)]
pub enum Task {
    List(Kind, Filter, u16, Option<String>),
    Open(Kind, u64, Option<String>, u16, Option<String>),
    Local,
    ClearRecent,
    Save(Draft, u64),
    Discard(u64),
    Submit(Draft),
}
pub enum Screen {
    List(Vec<Topic>, Option<String>, Vec<(String, String)>),
    Detail(Box<Topic>, Option<String>),
    Local(Box<Archive>),
    Verified(u64),
}
fn required(v: &Value, key: &str) -> Result<String> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or(Error::Response)
}
fn author(v: &Value) -> String {
    v["login"].as_str().unwrap_or("Deleted user").into()
}
fn nodes(v: &Value, limit: usize) -> Result<&[Value]> {
    v.as_array()
        .filter(|a| a.len() <= limit)
        .map(Vec::as_slice)
        .ok_or(Error::Response)
}
impl Service {
    pub fn collaborate(&self, p: &Project, task: Task, c: &Cancel) -> Result<Screen> {
        let _guard = WRITER.try_lock().map_err(|_| Error::Busy)?;
        check(c)?;
        let mut accounts = load(&self.path)?;
        if !accounts.users.contains_key(&p.account) || p.repository == 0 {
            return Err(Error::Missing);
        }
        let file = self
            .path
            .with_extension(format!("collab-v1-{}-{}", p.account, p.repository));
        match task {
            Task::Local => return Ok(Screen::Local(Box::new(Archive::read(&file, p)?))),
            Task::ClearRecent => return Archive::clear_recent(&file, p),
            Task::Save(d, stamp) => {
                d.validate(p)?;
                return Archive::update(&file, p, stamp, Some(d));
            }
            Task::Discard(stamp) => return Archive::update(&file, p, stamp, None),
            _ => (),
        }
        let grant = self.verify(&mut accounts, Some(p.account), None, c)?;
        check(c)?;
        self.lookup(&grant.access_token, &p.name, Some(p.repository))?;
        let session = Session {
            service: self,
            project: p,
            token: &grant.access_token,
            c,
        };
        let result = match task {
            Task::List(k, f, page, after) if page > 0 => match k {
                Kind::Issue => session.issue_list(
                    f,
                    page,
                    &accounts.users.get(&p.account).ok_or(Error::Missing)?.login,
                )?,
                Kind::Discussion => session.discussions(after)?,
            },
            Task::Open(kind, n, id, page, after) if n > 0 && page > 0 => {
                let (topic, next) = match kind {
                    Kind::Issue => session.issue(n, page)?,
                    Kind::Discussion => session.discussion(n, after)?,
                };
                if id.is_some_and(|id| id != topic.key.node) || topic.key.number != n {
                    return Err(Error::Changed);
                }
                Screen::Detail(Box::new(topic), next)
            }
            Task::Submit(d) => {
                d.validate(p)?;
                let n = match d.kind {
                    Kind::Issue => session.write_issue(&d)?,
                    Kind::Discussion => session.write_discussion(&d)?,
                };
                Screen::Verified(n)
            }
            _ => return Err(Error::Response),
        };
        check(c)?;
        if let Screen::Detail(t, _) = &result {
            Archive::remember(&file, p, t)?;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
