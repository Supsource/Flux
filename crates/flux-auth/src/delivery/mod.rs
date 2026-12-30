//! Explicit, worker-only GitHub Actions and release operations.
use super::*;
use crate::pulls::{Project, Session, Verb, clean, oid};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};
mod actions;
mod releases;
mod transfer;
pub use releases::Draft;
pub(super) use transfer::destination;
pub use transfer::log_lines;
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Run {
    repository: u64,
    id: u64,
    workflow: u64,
    attempt: u64,
    sha: String,
    status: String,
    conclusion: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Rerun,
    Failed,
    Cancel,
}
impl Control {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rerun => "Rerun all jobs",
            Self::Failed => "Rerun failed jobs",
            Self::Cancel => "Cancel run",
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct File {
    repository: u64,
    parent: u64,
    id: u64,
    artifact: bool,
    name: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Clone)]
pub enum Route {
    Workflows,
    Definition(Run),
    Annotations(Run, u64),
    Rules,
    Runs(Option<u64>, Option<String>),
    Attempt(Run),
    Jobs(Run),
    Job(Run, u64),
    Logs(Run, u64),
    Artifacts(Run),
    Deployments,
    Releases,
    Release(u64),
    Assets(u64),
    Settings,
    Local,
}
#[derive(Clone)]
pub enum Choice {
    Visit(Route),
    Control(Run, Control),
    Edit(Draft),
    Publish(Draft),
    Download(File),
    Upload(u64),
    Web(String),
    History(String),
}
pub struct Row {
    pub title: String,
    pub detail: String,
    pub choice: Option<Choice>,
}
pub struct Page {
    pub title: String,
    pub description: String,
    pub rows: Vec<Row>,
    pub next: bool,
    pub logs: Option<Arc<Vec<String>>>,
    pub confirm: Option<Arc<Plan>>,
    pub draft: Option<Draft>,
    pub revision: u64,
}
impl Page {
    fn new(title: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            rows: vec![],
            next: false,
            logs: None,
            confirm: None,
            draft: None,
            revision: 0,
        }
    }
    fn row(&mut self, title: impl Into<String>, detail: impl Into<String>, choice: Option<Choice>) {
        self.rows.push(Row {
            title: clean(&title.into(), 180),
            detail: clean(&detail.into(), 320),
            choice,
        })
    }
    fn visit(&mut self, title: impl Into<String>, detail: impl Into<String>, route: Route) {
        self.row(title, detail, Some(Choice::Visit(route)))
    }
    fn web(&mut self, p: &Project, path: &str) {
        self.row(
            "Open on GitHub ↗",
            "Browser account may differ",
            Some(Choice::Web(format!("https://github.com/{}/{path}", p.name))),
        )
    }
    fn review(&mut self, p: &Project, action: Mutation) {
        self.confirm = Some(Arc::new(Plan {
            visibility: String::new(),
            account: p.account,
            repository: p.repository,
            action,
        }))
    }
}
pub struct Plan {
    visibility: String,
    account: u64,
    repository: u64,
    action: Mutation,
}
enum Mutation {
    Run(Run, Control),
    Release(Draft, bool),
    Upload(u64, String, PathBuf, String, u64, String),
}
#[derive(Clone)]
pub enum Task {
    Browse(Route, u16),
    Review(Choice),
    Commit(Arc<Plan>),
    Save(Draft, u64),
    Delete(u64),
    Prepare(Draft),
    Generate(String),
    Download(File, PathBuf),
    Upload(u64, PathBuf),
}
fn number(v: &Value, key: &str) -> Result<u64> {
    v[key].as_u64().filter(|n| *n > 0).ok_or(Error::Response)
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Error::Response)
}
fn label<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("—")
}
fn rows(v: &Value, max: usize) -> Result<&[Value]> {
    v.as_array()
        .filter(|a| a.len() <= max)
        .map(Vec::as_slice)
        .ok_or(Error::Response)
}
impl Service {
    pub fn deliver(&self, p: &Project, task: Task, c: &Cancel) -> Result<Page> {
        let _lock = WRITER.try_lock().map_err(|_| Error::Busy)?;
        check(c)?;
        let mut accounts = load(&self.path)?;
        if !accounts.users.contains_key(&p.account) || p.repository == 0 {
            return Err(Error::Missing);
        }
        let file = self
            .path
            .with_extension(format!("release-v1-{}-{}", p.account, p.repository));
        match task {
            Task::Browse(Route::Local, _) => return releases::local(&file, p, None),
            Task::Save(d, r) => return releases::local(&file, p, Some((r, Some(d)))),
            Task::Delete(r) => return releases::local(&file, p, Some((r, None))),
            _ => (),
        }
        let grant = self.verify(&mut accounts, Some(p.account), None, c)?;
        check(c)?;
        let repo = self.lookup(&grant.access_token, &p.name, Some(p.repository))?;
        let s = Session {
            service: self,
            project: p,
            token: &grant.access_token,
            c,
        };
        let writer = repo.permissions.as_ref().is_some_and(|v| v.push || v.admin)
            && !repo.archived
            && !repo.disabled;
        let visibility = repo.visibility();
        let mut result = match task {
            Task::Browse(route, n) if n > 0 => match route {
                Route::Release(_) | Route::Assets(_) | Route::Releases => {
                    s.releases(route, n, writer)
                }
                Route::Settings => {
                    let mut page = Page::new(
                        "Repository settings",
                        "Read only · GitHub enforces access and branch policies.",
                    );
                    page.row("Visibility", repo.visibility(), None);
                    page.row(
                        "Default branch",
                        repo.default_branch.as_deref().unwrap_or("Unknown"),
                        None,
                    );
                    page.row(
                        "Description",
                        repo.description.as_deref().unwrap_or("—"),
                        None,
                    );
                    page.row(
                        "Repository state",
                        if repo.archived {
                            "Archived"
                        } else if repo.disabled {
                            "Disabled"
                        } else {
                            "Active"
                        },
                        None,
                    );
                    if let Some(rights) = repo.permissions {
                        page.row(
                            "User role",
                            if rights.admin {
                                "Administrator"
                            } else if rights.push {
                                "Write"
                            } else {
                                "Read"
                            },
                            None,
                        )
                    }
                    if let Some(site) = &repo.homepage {
                        page.row("Homepage", site, None)
                    }
                    if let Some(topics) = &repo.topics {
                        page.row("Topics", topics.join(", "), None)
                    }
                    page.visit(
                        "Repository rulesets",
                        "Read only · visibility depends on permissions",
                        Route::Rules,
                    );
                    page.web(p, "settings");
                    Ok(page)
                }
                _ => s.actions(route, n, writer),
            },
            Task::Review(Choice::Control(r, k)) if writer => s.control(&r, k, false),
            Task::Review(Choice::Publish(d)) if writer => s.release_change(&d, true, false),
            Task::Generate(tag) if writer => s.generate_notes(&tag),
            Task::Prepare(d) if writer => s.release_change(&d, false, false),
            Task::Download(f, path) => s.download(&f, &path),
            Task::Upload(id, path) if writer => s.upload(id, &path, None),
            Task::Commit(plan)
                if writer
                    && plan.visibility == visibility
                    && plan.account == p.account
                    && plan.repository == p.repository =>
            {
                match &plan.action {
                    Mutation::Run(r, k) => s.control(r, *k, true),
                    Mutation::Release(d, publish) => s.release_change(d, *publish, true),
                    Mutation::Upload(id, revision, path, name, size, digest) => {
                        s.upload(*id, path, Some((revision, name, *size, digest)))
                    }
                }
            }
            _ => Err(Error::Denied),
        }?;
        if let Some(plan) = result.confirm.as_mut() {
            Arc::get_mut(plan).ok_or(Error::Changed)?.visibility = visibility.into();
            result.description = format!(
                "{visibility} repository · ID {} · account ID {}\n{}",
                p.repository, p.account, result.description
            );
        }
        check(c)?;
        Ok(result)
    }
}
impl Session<'_> {
    fn batch(&self, path: &str, n: u16, page: &mut Page) -> Result<Value> {
        let join = if path.contains('?') { '&' } else { '?' };
        let mut info = PageInfo::default();
        let v = self.call(format!("{path}{join}per_page=20&page={n}"), None, &mut info)?;
        page.next = info.next;
        Ok(v)
    }
}

#[cfg(test)]
mod tests;
