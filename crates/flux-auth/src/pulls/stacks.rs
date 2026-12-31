//! Explicit, same-repository stack steps. No background synchronization or implicit adoption.
use super::*;
use flux_core::{Storage, branches::Pending};
use flux_git::{
    advanced::stacks::Workspace,
    remote::{Operation, Outcome, State},
};
use sha2::{Digest, Sha256};
use std::fs;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub account: u64,
    pub repository: u64,
    pub remote: String,
    pub name: String,
    pub stack: u64,
    family: String,
}
impl Scope {
    pub fn project(&self) -> Project {
        Project {
            account: self.account,
            repository: self.repository,
            name: self.name.clone(),
        }
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    head: String,
    base: String,
    verified: Option<String>,
    pull: Option<Revision>,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Link,
    Adopt,
    Create,
    Retarget,
    Publish,
    Advance,
    Lease,
    Reconcile,
}
impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Self::Link => "Link member",
            Self::Adopt => "Adopt pull request",
            Self::Create => "Create pull request",
            Self::Retarget => "Change PR base",
            Self::Publish => "Create remote branch",
            Self::Advance => "Fast-forward",
            Self::Lease => "Rewrite with exact lease",
            Self::Reconcile => "Reconcile observation",
        }
    }
    fn git(self) -> bool {
        matches!(self, Self::Publish | Self::Advance | Self::Lease)
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IntentRecord {
    node: u64,
    step: Step,
    head: String,
    base: String,
    tip: String,
    parent: String,
    old: Option<String>,
    prior: Option<Revision>,
    draft: bool,
    started: u64,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    version: u8,
    scope: Scope,
    links: BTreeMap<u64, Link>,
    pending: Option<IntentRecord>,
    completed: Vec<IntentRecord>,
    drafts: BTreeMap<u64, Composition>,
}
fn hash(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
impl Book {
    fn empty(scope: Scope) -> Self {
        Self {
            version: 1,
            scope,
            links: BTreeMap::new(),
            pending: None,
            completed: vec![],
            drafts: BTreeMap::new(),
        }
    }
    fn file(&self, service: &Service) -> PathBuf {
        let k = &self.scope;
        service.path.with_extension(format!(
            "stack-{}-{}-{}-{}.json",
            k.family, k.account, k.repository, k.stack
        ))
    }
    fn read(&self, service: &Service) -> Result<Self> {
        let path = self.file(service);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::empty(self.scope.clone()));
            }
            Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => (),
            _ => return Err(Error::Metadata),
        }
        let b: Self =
            serde_json::from_slice(&fs::read(path).map_err(metadata)?).map_err(metadata)?;
        if b.drafts.len() > 256
            || b.drafts.values().any(|d| {
                !oid(&d.head)
                    || !oid(&d.base)
                    || !valid(&d.target)
                    || d.title.len() > 256
                    || d.body.len() > 32000
            })
            || b.completed.iter().chain(&b.pending).any(|r| {
                !valid(&r.head)
                    || !valid(&r.base)
                    || !oid(&r.tip)
                    || !oid(&r.parent)
                    || r.old.as_ref().is_some_and(|id| !oid(id))
            })
            || b.version != 1
            || b.scope != self.scope
            || b.links.len() > 256
            || b.completed.len() > 128
            || b.links.values().any(|l| {
                !valid(&l.head)
                    || !valid(&l.base)
                    || l.pull.as_ref().is_some_and(|r| {
                        r.repository != b.scope.repository
                            || r.source != Some(r.repository)
                            || r.branch != l.head
                            || r.number == 0
                            || r.id == 0
                    })
            })
        {
            return Err(Error::Metadata);
        }
        Ok(b)
    }
    fn save(&self, service: &Service, next: &Self) -> Result<()> {
        let path = self.file(service);
        let dir = path.parent().ok_or(Error::Metadata)?;
        let data = serde_json::to_vec(next).map_err(metadata)?;
        if next.drafts.len() > 256
            || data.len() > 1024 * 1024
            || next.links.len() > 256
            || next.completed.len() > 128
        {
            return Err(Error::Metadata);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(metadata)?;
        tmp.write_all(&data).map_err(metadata)?;
        tmp.as_file().sync_all().map_err(metadata)?;
        if self.read(service)? != *self {
            return Err(Error::Changed);
        }
        tmp.persist(&path).map_err(metadata)?;
        #[cfg(unix)]
        fs::File::open(dir)
            .and_then(|f| f.sync_all())
            .map_err(metadata)?;
        Ok(())
    }
}
fn valid(name: &str) -> bool {
    writes::branch(name) && !name.starts_with("refs/") && !name.starts_with('-') && name != "HEAD"
}
fn local(r: &str) -> Result<&str> {
    r.strip_prefix("refs/heads/")
        .filter(|s| valid(s))
        .ok_or(Error::Name)
}
#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub head: String,
    pub base: String,
    pub tip: String,
    pub parent: String,
    pub remote: Option<String>,
    pub target: Option<String>,
    pub pull: Option<Revision>,
    pub state: &'static str,
    pub linked: bool,
    pub adopted: bool,
    pub health: &'static str,
    pub action: Option<Step>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Report {
    common: PathBuf,
    checkout: PathBuf,
    profile: PathBuf,
    endpoint: String,
    book: Book,
    rows: Vec<Row>,
}
impl Report {
    pub fn simulated(&self) -> bool {
        self.book.scope.family == "fixture"
    }
    pub fn scope(&self) -> &Scope {
        &self.book.scope
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    pub fn composition(&self, row: &Row) -> Option<&Composition> {
        self.book.drafts.get(&row.id)
    }
    pub fn save_composition(
        &self,
        store: &Storage,
        index: usize,
        title: String,
        body: String,
        draft: bool,
    ) -> Result<Self> {
        if self.simulated() {
            return Err(Error::Denied);
        }
        // No account or vault access. Serialize against stack submissions for this family.
        let service = Service::new(store.accounts_path());
        if self.profile != service.path
            || self.scope().family != hash(self.common.as_os_str().as_encoded_bytes())
        {
            return Err(Error::Mismatch);
        }
        let _guard = store
            .publication_lock(&self.common)
            .map_err(|_| Error::Busy)?;
        let row = self.rows.get(index).ok_or(Error::Missing)?;
        if title.len() > 256
            || title.chars().any(char::is_control)
            || body.len() > 32000
            || body.contains('\0')
            || row.pull.is_some()
            || self.composition(row).is_some_and(|v| !v.matches(row))
        {
            return Err(Error::Changed);
        }
        let mut next = self.clone();
        next.book.drafts.insert(
            row.id,
            Composition {
                head: row.tip.clone(),
                base: row.parent.clone(),
                target: row.base.clone(),
                title,
                body,
                draft,
            },
        );
        self.book.save(&service, &next.book)?;
        Ok(next)
    }
    pub fn latest(&self) -> Option<(&str, Step)> {
        self.book
            .completed
            .last()
            .map(|r| (r.head.as_str(), r.step))
    }
    pub fn completed(&self) -> usize {
        self.book.completed.len()
    }
    pub fn pending(&self) -> Option<(u64, Step)> {
        self.book.pending.as_ref().map(|r| (r.node, r.step))
    }
    pub fn review(&self, index: usize, title: String, body: String, draft: bool) -> Result<Review> {
        let row = self.rows.get(index).ok_or(Error::Missing)?;
        let step = row.action.ok_or(Error::Changed)?;
        if step == Step::Create && self.composition(row).is_some_and(|d| !d.matches(row)) {
            return Err(Error::Changed);
        }
        if step == Step::Create
            && (title.trim().is_empty()
                || title.len() > 256
                || title.chars().any(char::is_control)
                || body.len() > 32000
                || body.contains('\0'))
        {
            return Err(Error::Name);
        }
        Ok(Review {
            report: self.clone(),
            index,
            step,
            title,
            body,
            draft,
        })
    }
}
pub struct Review {
    report: Report,
    index: usize,
    step: Step,
    title: String,
    body: String,
    draft: bool,
}
impl Review {
    pub fn step(&self) -> Step {
        self.step
    }
    pub fn row(&self) -> &Row {
        &self.report.rows[self.index]
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn body(&self) -> &str {
        &self.body
    }
    pub fn draft(&self) -> bool {
        self.draft
    }
}
impl Session<'_> {
    fn observed_ref(&self, name: &str) -> Result<Option<String>> {
        if !valid(name) {
            return Err(Error::Name);
        }
        let mut page = PageInfo::default();
        let rows: Vec<Value> =
            self.call(format!("git/matching-refs/heads/{name}"), None, &mut page)?;
        if page.next {
            return Err(Error::Response);
        }
        let mut tip = None;
        if rows.len() > 256 {
            return Err(Error::Response);
        }
        for row in rows {
            let reference = row["ref"].as_str().ok_or(Error::Response)?;
            if !reference.starts_with(&format!("refs/heads/{name}")) {
                return Err(Error::Mismatch);
            }
            if reference == format!("refs/heads/{name}") {
                if tip.is_some() || row["object"]["type"] != "commit" {
                    return Err(Error::Response);
                }
                tip = Some(
                    row["object"]["sha"]
                        .as_str()
                        .filter(|v| oid(v))
                        .ok_or(Error::Response)?
                        .to_owned(),
                )
            }
        }
        Ok(tip)
    }
    fn find_pull(&self, head: &str, known: Option<&Revision>) -> Result<Option<Pull>> {
        let owner = self.project.name.split_once('/').ok_or(Error::Name)?.0;
        let pull = if let Some(r) = known {
            let p = self.detail(r.number, None)?;
            if r.id != p.id {
                return Err(Error::Mismatch);
            }
            p
        } else {
            let mut info = PageInfo::default();
            let mut list: Vec<Pull> = self.call(
                format!("pulls?state=open&head={owner}:{head}&per_page=2"),
                None,
                &mut info,
            )?;
            if info.next || list.len() > 1 {
                return Err(Error::Changed);
            }
            let Some(p) = list.pop() else { return Ok(None) };
            p
        };
        pull.validate(self.project)?;
        if pull.head.branch != head
            || !pull.head.repo.as_ref().is_some_and(|r| {
                r.id == self.project.repository
                    && r.full_name.eq_ignore_ascii_case(&self.project.name)
            })
            || !matches!(pull.state.as_str(), "open" | "closed")
        {
            return Err(Error::Mismatch);
        }
        Ok(Some(pull))
    }
    fn observe(&self, w: &Workspace, state: &State, book: Book, repo: &Repo) -> Result<Report> {
        let scope = &book.scope;
        let s = w
            .stacks()
            .iter()
            .find(|s| s.id == scope.stack)
            .ok_or(Error::Missing)?;
        let mut rows = vec![];
        let relations = w
            .relationships(scope.stack, self.c)
            .map_err(|_| check(self.c).err().unwrap_or(Error::Changed))?;
        let mut target = self.observed_ref(local(&s.base)?)?;
        let mut ready = true;
        let mut prior_pull = true;
        let can_push =
            repo.permissions.as_ref().is_some_and(|v| v.push) && !repo.archived && !repo.disabled;
        for (i, node) in s.nodes.iter().enumerate() {
            let head = local(&node.reference)?;
            let parent_ref = s.parent(i).ok_or(Error::Changed)?;
            let base = local(parent_ref)?;
            let tip = &w.catalog().get(&node.reference).ok_or(Error::Changed)?.tip;
            let parent = &w.catalog().get(parent_ref).ok_or(Error::Changed)?.tip;
            let remote = self.observed_ref(head)?;
            let link = book.links.get(&node.id);
            if link.is_some_and(|l| l.head != head) {
                return Err(Error::Mismatch);
            }
            let known = link.and_then(|l| l.pull.as_ref());
            let pr = self.find_pull(head, known)?;
            let pull = pr.as_ref().map(Pull::revision);
            let status = pr.as_ref().map_or("No open PR", Pull::status);
            if pr
                .as_ref()
                .is_some_and(|p| p.merged_at.is_some() && p.state != "closed")
            {
                return Err(Error::Response);
            }
            let aligned = parent == &node.boundary
                && relations[i]
                    .as_ref()
                    .is_some_and(|r| r.only_left == 0 && r.only_right > 0);
            let synced = remote.as_ref() == Some(tip);
            let base_ok = target.as_ref() == Some(parent);
            let (health, action) = if status == "Merged" {
                ("Merged · review descendants", None)
            } else if status == "Closed" {
                ("Closed · inspect", None)
            } else if !aligned {
                ("Inspect local dependency", None)
            } else if !base_ok || !ready {
                ("Parent not synchronized", None)
            } else if pull
                .as_ref()
                .is_some_and(|r| Some(&r.head) != remote.as_ref())
            {
                ("PR head changed", None)
            } else if known.is_none() && pull.is_some() {
                ("Review existing PR", Some(Step::Adopt))
            } else if !synced {
                match remote.as_deref() {
                    None if known.is_some() || link.is_some_and(|v| v.verified.is_some()) => {
                        ("Remote branch disappeared", None)
                    }
                    None => ("Unpublished", Some(Step::Publish)),
                    Some(old) if state.tracking(&scope.remote, head) != Some(old) => {
                        ("Fetch and compare", None)
                    }
                    Some(old) => match w.catalog().relation(old, tip, self.c) {
                        Ok(r) if r.only_left == 0 => ("Ahead", Some(Step::Advance)),
                        Ok(r) if r.only_right == 0 => ("Behind · inspect", None),
                        Ok(r)
                            if r.bases.len() == 1
                                && link.and_then(|l| l.verified.as_deref()) == Some(old) =>
                        {
                            ("Diverged", Some(Step::Lease))
                        }
                        Ok(r) if r.bases.len() == 1 => ("Remote changed · inspect", None),
                        _ => ("Unknown ancestry", None),
                    },
                }
            } else if !prior_pull {
                ("Parent PR required", None)
            } else if let Some(r) = &pull {
                if r.head != *tip {
                    ("PR head changed", None)
                } else if r.target != base {
                    ("Base mismatch", Some(Step::Retarget))
                } else if r.base != *parent {
                    ("PR base changed", None)
                } else {
                    ("Synchronized", None)
                }
            } else {
                ("Ready for PR", Some(Step::Create))
            };
            let mut row = Row {
                id: node.id,
                head: head.into(),
                base: base.into(),
                tip: tip.clone(),
                parent: parent.clone(),
                remote: remote.clone(),
                target: target.clone(),
                pull,
                state: status,
                linked: link.is_some(),
                adopted: known.is_some(),
                health,
                action,
            };
            if let Some(p) = &book.pending {
                row.action =
                    (p.node == row.id && matches_result(p, &row)).then_some(Step::Reconcile)
            } else if link.is_none() {
                row.action = Some(Step::Link)
            } else if row.action != Some(Step::Adopt)
                && (!can_push || repo.default_branch.as_deref() == Some(head))
            {
                row.action = None;
                if !synced {
                    row.health = "Restricted branch or access"
                }
            }
            ready &= aligned && base_ok && synced && status != "Merged" && status != "Closed";
            prior_pull &= known.is_some() && health == "Synchronized";
            rows.push(row);
            target = remote;
        }
        Ok(Report {
            common: state.common().into(),
            checkout: w.catalog().snapshot().location.git_dir.clone(),
            profile: self.service.path.clone(),
            endpoint: if scope.family == "fixture" {
                String::new()
            } else {
                hash(
                    state
                        .remote(&scope.remote)
                        .and_then(|r| r.destination(true))
                        .map_err(|_| Error::Destination)?
                        .as_bytes(),
                )
            },
            book,
            rows,
        })
    }
}
fn matches_result(p: &IntentRecord, row: &Row) -> bool {
    if p.head != row.head || p.node != row.id || row.remote.as_ref() != Some(&p.tip) {
        return false;
    }
    if p.step.git() {
        return true;
    }
    row.pull.as_ref().is_some_and(|r| {
        r.target == p.base
            && r.head == p.tip
            && r.base == p.parent
            && p.prior
                .as_ref()
                .is_none_or(|v| v.id == r.id && v.number == r.number)
    })
}

#[derive(Clone)]
pub struct Target {
    pub remote: String,
    pub account: u64,
    pub repository: u64,
    pub stack: u64,
}
impl Target {
    pub fn inspect(&self, store: &Storage, w: &Workspace, c: &Cancel) -> Result<Report> {
        self.run(store, w, None, c)
    }
    pub fn confirm(
        &self,
        store: &Storage,
        w: &Workspace,
        review: &Review,
        c: &Cancel,
    ) -> Result<()> {
        if review.report.simulated() {
            return Err(Error::Denied);
        }
        self.run(store, w, Some(review), c).map(drop)
    }
    fn run(
        &self,
        store: &Storage,
        w: &Workspace,
        review: Option<&Review>,
        c: &Cancel,
    ) -> Result<Report> {
        let _guard = WRITER.try_lock().map_err(|_| Error::Busy)?;
        let service = Service::new(store.accounts_path());
        let snap = w.catalog().snapshot();
        let _lock = store
            .publication_lock(&snap.location.common_dir)
            .map_err(metadata)?;
        let state = State::inspect(snap.clone(), c).map_err(|_| Error::Destination)?;
        let remote = &self.remote;
        let verify = Operation::Verify { push: true };
        let url = state
            .credential_destination(remote, &verify, c)
            .map_err(|_| Error::Destination)?;
        if state.remote(remote).and_then(|r| r.destination(false)).ok() != Some(url)
            || self.account == 0
            || self.repository == 0
        {
            return Err(Error::Destination);
        }
        let scope = Scope {
            family: hash(state.common().as_os_str().as_encoded_bytes()),
            stack: self.stack,
            remote: remote.clone(),
            name: remote_name(url)?.into(),
            account: self.account,
            repository: self.repository,
        };
        let book = Book::empty(scope.clone()).read(&service)?;
        w.current().map_err(|_| Error::Changed)?;
        if let Some(v) = review
            && (v.report.simulated()
                || v.report.book != book
                || w.pending().is_some()
                || w.checkpoint().is_some())
        {
            return Err(Error::Changed);
        }
        let project = scope.project();
        let mut a = load(&service.path)?;
        a.resolve(url, Some(self.account), None, None)?;
        let grant = service.verify(&mut a, Some(self.account), None, c)?;
        let repo = service.lookup(&grant.access_token, &project.name, Some(self.repository))?;
        let session = Session {
            service: &service,
            project: &project,
            token: &grant.access_token,
            c,
        };
        let report = session.observe(w, &state, book, &repo)?;
        check(c)?;
        state
            .credential_destination(remote, &verify, c)
            .map_err(|_| Error::Changed)?;
        w.current().map_err(|_| Error::Changed)?;
        if let Some(v) = review {
            if report != v.report {
                return Err(Error::Changed);
            }
            session.apply(store, &state, v, url)?;
        }
        Ok(report)
    }
}
impl Row {
    fn link(&self, pull: Option<Revision>) -> Link {
        Link {
            head: self.head.clone(),
            base: self.base.clone(),
            verified: self.remote.clone(),
            pull,
        }
    }
}
impl Session<'_> {
    fn apply(&self, store: &Storage, state: &State, v: &Review, url: &str) -> Result<()> {
        let book = &v.report.book;
        let row = v.row();
        let mut next = book.clone();
        let common = state.common();
        let remote = &book.scope.remote;
        let pending = store.pending(common).map_err(metadata)?;
        check(self.c)?;
        match v.step {
            Step::Link | Step::Adopt => {
                next.links.insert(
                    row.id,
                    row.link(if v.step == Step::Adopt {
                        row.pull.clone()
                    } else {
                        None
                    }),
                );
                return book.save(self.service, &next);
            }
            Step::Reconcile => {
                let p = book.pending.as_ref().ok_or(Error::Changed)?;
                if !matches_result(p, row) {
                    return Err(Error::Changed);
                }
                if p.step.git() {
                    let key = Credential::github(url, Zeroizing::new(self.token.to_owned()))
                        .map_err(|_| Error::Invalid)?;
                    if state
                        .execute(
                            remote,
                            &row.head,
                            Operation::Verify { push: true },
                            Some(key),
                            self.c,
                            |_| {},
                        )
                        .ok()
                        != Some(Outcome::Verified(Some(p.tip.clone())))
                    {
                        return Err(Error::Pending);
                    }
                    if let Some(old) = pending {
                        if !old.matches(url, &row.head)
                            || old.intended != p.tip
                            || old.expected != p.old
                            || old.operation != "stack"
                        {
                            return Err(Error::Pending);
                        }
                        store.resolve_push(common, &old).map_err(metadata)?
                    }
                }
                return book.finish(
                    self.service,
                    row,
                    if p.step.git() {
                        book.links.get(&row.id).and_then(|l| l.pull.clone())
                    } else {
                        row.pull.clone()
                    },
                );
            }
            _ => (),
        }
        if pending.is_some() || book.pending.is_some() {
            return Err(Error::Pending);
        }
        if book.completed.len() >= 128 {
            return Err(Error::Metadata);
        }
        let op = IntentRecord {
            node: row.id,
            step: v.step,
            head: row.head.clone(),
            base: row.base.clone(),
            tip: row.tip.clone(),
            parent: row.parent.clone(),
            old: row.remote.clone(),
            prior: row.pull.clone(),
            draft: v.draft,
            started: now()?,
        };
        let prepared = if v.step == Step::Create {
            let plan = self.prepare(
                row.base.clone(),
                row.head.clone(),
                v.title.clone(),
                v.body.clone(),
            )?;
            if plan.from != row.tip || plan.to != row.parent {
                return Err(Error::Changed);
            }
            Some(plan)
        } else {
            None
        };
        next.pending = Some(op);
        // Reserve enough headroom for the verified revision before any submission.
        if serde_json::to_vec(&next).map_err(metadata)?.len() > 1024 * 1024 - 4096 {
            return Err(Error::Metadata);
        }

        check(self.c)?;
        book.save(self.service, &next)?;
        let mut verified = row.clone();
        let pull = if v.step.git() {
            let record = Pending::new(
                state.root(),
                url,
                remote.clone(),
                row.head.clone(),
                row.tip.clone(),
                row.remote.clone(),
                "stack",
            );
            store.begin_push(common, &record).map_err(metadata)?;
            let key = || {
                Credential::github(url, Zeroizing::new(self.token.to_owned()))
                    .map(Some)
                    .map_err(|_| Error::Invalid)
            };
            let op = Operation::Member {
                tip: row.tip.clone(),
                expected: row.remote.clone(),
                rewrite: v.step == Step::Lease,
            };
            let sent = state.execute(remote, &row.head, op, key()?, self.c, |_| {});
            if let Err(e) = sent
                && !matches!(
                    e,
                    flux_git::remote::Issue::Uncertain | flux_git::remote::Issue::Published
                )
            {
                store.resolve_push(common, &record).map_err(metadata)?;
                next.save(self.service, book)?;
                return Err(Error::Rejected);
            }
            // A successful push can legitimately have advanced tracking refs.
            let repo =
                flux_git::Repository::open(state.root(), self.c).map_err(|_| Error::Pending)?;
            let snap = repo
                .snapshot(0, Default::default(), self.c)
                .map_err(|_| Error::Pending)?;
            let fresh = State::inspect(snap.into(), self.c).map_err(|_| Error::Pending)?;
            let verify = Operation::Verify { push: true };
            if fresh.common() != common
                || fresh.credential_destination(remote, &verify, self.c).ok() != Some(url)
                || fresh
                    .execute(remote, &row.head, verify, key()?, self.c, |_| {})
                    .ok()
                    != Some(Outcome::Verified(Some(row.tip.clone())))
            {
                return Err(Error::Pending);
            }
            store.resolve_push(common, &record).map_err(metadata)?;
            verified.remote = Some(row.tip.clone());
            book.links.get(&row.id).and_then(|l| l.pull.clone())
        } else {
            match self.write_pull(v, prepared) {
                Ok(revision) => Some(revision),
                Err(
                    e @ (Error::Denied
                    | Error::Rejected
                    | Error::Rate
                    | Error::Retry(_)
                    | Error::Invalid
                    | Error::Changed),
                ) => {
                    next.save(self.service, book)?;
                    return Err(e);
                }
                Err(_) => return Err(Error::Pending),
            }
        };
        next.finish(self.service, &verified, pull)
    }
    fn write_pull(&self, v: &Review, prepared: Option<NewPull>) -> Result<Revision> {
        let row = v.row();
        let (reply, number) = if let Some(p) = prepared {
            let payload = json!({"base":p.base,"head":p.head,"title":p.title,"body":p.description,"draft":v.draft});
            let reply = self.submit("pulls".into(), Verb::Post, payload, "stack-create", &p)?;
            let n = reply["number"].as_u64().ok_or(Error::Pending)?;
            (reply, n)
        } else {
            let r = row.pull.as_ref().ok_or(Error::Changed)?;
            let old = self.detail(r.number, Some(r))?;
            if old.state != "open"
                || old.merged_at.is_some()
                || self.observed_ref(&row.base)?.as_ref() != Some(&row.parent)
            {
                return Err(Error::Changed);
            }
            let value = self.submit(
                format!("pulls/{}", r.number),
                Verb::Patch,
                json!({"base":row.base}),
                "stack-base",
                r,
            )?;
            (value, r.number)
        };
        let actual = self.detail(number, None).map_err(|_| Error::Pending)?;
        let rev = actual.revision();
        if reply["id"] != rev.id
            || actual.state != "open"
            || rev.source != Some(self.project.repository)
            || rev.head != row.tip
            || rev.base != row.parent
            || rev.branch != row.head
            || rev.target != row.base
            || row.pull.as_ref().is_some_and(|r| r.id != rev.id)
            || v.step == Step::Create
                && (actual.draft.unwrap_or(false) != v.draft
                    || actual.title != v.title
                    || actual
                        .body
                        .as_deref()
                        .unwrap_or_default()
                        .replace("\r\n", "\n")
                        != v.body.replace("\r\n", "\n"))
        {
            return Err(Error::Pending);
        }
        Ok(rev)
    }
}
impl Book {
    fn finish(&self, service: &Service, row: &Row, pull: Option<Revision>) -> Result<()> {
        let mut next = self.clone();
        next.completed
            .push(next.pending.take().ok_or(Error::Pending)?);
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.step == Step::Create)
        {
            next.drafts.remove(&row.id);
        }
        next.links.insert(row.id, row.link(pull));
        self.save(service, &next).map_err(|_| Error::Pending)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Composition {
    head: String,
    base: String,
    target: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
}
impl Composition {
    pub fn matches(&self, row: &Row) -> bool {
        self.head == row.tip && self.base == row.parent && self.target == row.base
    }
}

#[cfg(any(test, feature = "stack-fixtures"))]
pub mod fixture;
#[cfg(test)]
mod tests;
