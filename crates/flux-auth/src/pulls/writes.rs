use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;

#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
    pub revision: Revision,
    pub body: String,
    pub anchor: Option<Anchor>,
    pub updated: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Intent {
    Comment,
    Inline,
    Reply(u64),
    Approve,
    Changes,
    Review,
    Close,
    Reopen,
    Merge,
}
impl Intent {
    pub fn label(self) -> &'static str {
        match self {
            Self::Comment => "Post comment",
            Self::Inline => "Post inline",
            Self::Reply(_) => "Reply",
            Self::Approve => "Approve",
            Self::Changes => "Request changes",
            Self::Review => "Submit review",
            Self::Close => "Close pull request",
            Self::Reopen => "Reopen",
            Self::Merge => "Merge commit",
        }
    }
}
#[derive(Clone, Serialize, PartialEq, Eq)]
pub struct NewPull {
    pub base: String,
    pub head: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub from: String,
    pub to: String,
}
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub(super) fn branch(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s.split('/').all(|v| {
            !v.is_empty()
                && !v.starts_with('.')
                && !v.ends_with('.')
                && !v.ends_with(".lock")
                && !v.contains("..")
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
}
impl Session<'_> {
    fn limit_drafts(&self) -> Result<()> {
        let prefix = self
            .local("draft", "")
            .file_name()
            .ok_or(Error::Metadata)?
            .to_os_string();
        let dir = self.service.path.parent().ok_or(Error::Metadata)?;
        let mut count = 0;
        for item in std::fs::read_dir(dir).map_err(metadata)? {
            check(self.c)?;
            if item
                .map_err(metadata)?
                .file_name()
                .as_encoded_bytes()
                .starts_with(prefix.as_encoded_bytes())
            {
                count += 1;
                if count >= 128 {
                    return Err(Error::Metadata);
                }
            }
        }
        Ok(())
    }
    fn local(&self, kind: &str, key: &str) -> PathBuf {
        self.service.path.with_extension(format!(
            "pr-{kind}-{}-{}-{key}",
            self.project.account, self.project.repository
        ))
    }
    pub(super) fn load_draft(&self, r: &Revision) -> Result<Option<Draft>> {
        if r.repository != self.project.repository {
            return Err(Error::Mismatch);
        }
        let path = self.local("draft", &r.id.to_string());
        if !path.try_exists().map_err(metadata)? {
            return Ok(None);
        }
        let mut data = vec![];
        std::fs::File::open(path)
            .map_err(metadata)?
            .take(65537)
            .read_to_end(&mut data)
            .map_err(metadata)?;
        if data.len() > 65536 {
            return Err(Error::Metadata);
        }
        let d: Draft = decode(&data).map_err(metadata)?;
        if d.revision.id != r.id || d.revision.number != r.number {
            return Err(Error::Metadata);
        }
        Ok(Some(d))
    }
    pub(super) fn save(&self, r: &Revision, draft: Option<&Draft>) -> Result<()> {
        if r.repository != self.project.repository {
            return Err(Error::Mismatch);
        }
        let path = self.local("draft", &r.id.to_string());
        let old = self.load_draft(r)?;
        if let Some(d) = draft {
            if d.revision != *r || old.is_some_and(|v| v.revision != *r) {
                return Err(Error::Changed);
            }
            if !path.try_exists().map_err(metadata)? {
                self.limit_drafts()?;
            }
            let mut value = d.clone();
            value.updated = now()?;
            let data = serde_json::to_vec(&value).map_err(metadata)?;
            if data.len() > 65536 {
                return Err(Error::Response);
            }
            let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Metadata)?)
                .map_err(metadata)?;
            file.write_all(&data).map_err(metadata)?;
            file.as_file().sync_all().map_err(metadata)?;
            check(self.c)?;
            file.persist(path).map_err(metadata)?;
        } else if old.is_some() {
            std::fs::remove_file(path).map_err(metadata)?
        }
        Ok(())
    }
    // Reserve before sending. A lost response is never treated as a failed write.
    pub(crate) fn submit(
        &self,
        path: String,
        verb: Verb,
        body: Value,
        category: &str,
        key: &impl Serialize,
    ) -> Result<Value> {
        let bytes = serde_json::to_vec(&(category, key, &path, &body)).map_err(metadata)?;
        self.reserved(category, key, &bytes, || {
            self.call(path, Some((verb, body)), &mut PageInfo::default())
        })
    }
    pub(crate) fn reserved(
        &self,
        category: &str,
        key: &impl Serialize,
        bytes: &[u8],
        send: impl FnOnce() -> Result<Value>,
    ) -> Result<Value> {
        let marker = self.local("receipt", &digest(bytes));
        if marker.try_exists().map_err(metadata)? {
            return Err(Error::Pending);
        }
        let mut file = tempfile::NamedTempFile::new_in(marker.parent().ok_or(Error::Metadata)?)
            .map_err(metadata)?;
        let scope = serde_json::to_value(key).map_err(metadata)?;
        let receipt = json!({"version":1,"kind":category,"time":now()?,"account":self.project.account,"repository":self.project.repository,"resource":scope["kind"],"attempt":scope["attempt"],"number":scope["number"],"pull":if scope.get("kind").is_none(){scope["number"].clone()}else{Value::Null},"head":scope.get("head").filter(|v|v.as_str().is_some_and(oid)).unwrap_or(&scope["from"])});
        writeln!(file, "{receipt}").map_err(metadata)?;
        file.as_file().sync_all().map_err(metadata)?;
        check(self.c)?;
        let mut record = file.persist_noclobber(&marker).map_err(metadata)?;
        let value: Value = match send() {
            Ok(v) => v,
            Err(
                e @ (Error::Denied
                | Error::Rejected
                | Error::Invalid
                | Error::Rate
                | Error::Retry(_)),
            ) => {
                drop(record);
                std::fs::remove_file(marker).map_err(metadata)?;
                return Err(e);
            }
            Err(_) => return Err(Error::Pending),
        };
        if let Some(id) = value["id"].as_u64() {
            writeln!(record, "id {id}").map_err(|_| Error::Pending)?;
            record.sync_all().map_err(|_| Error::Pending)?
        }
        Ok(value)
    }
    pub(super) fn prepare(
        &self,
        base: String,
        head: String,
        title: String,
        description: String,
    ) -> Result<NewPull> {
        if !branch(&base)
            || !branch(&head)
            || base == head
            || description.len() > 32000
            || description.contains('\0')
            || title.trim().is_empty()
            || title.len() > 256
            || title.chars().any(char::is_control)
        {
            return Err(Error::Response);
        }
        let read = |name: &str| -> Result<String> {
            let value: Value = self.get(format!("git/ref/heads/{name}"))?;
            if value["ref"] != format!("refs/heads/{name}") {
                return Err(Error::Changed);
            }
            value["object"]["sha"]
                .as_str()
                .filter(|s| oid(s))
                .map(String::from)
                .ok_or(Error::Response)
        };
        let from = read(&head)?;
        let to = read(&base)?;
        let comparison: Value = self.get(format!("compare/{to}...{from}?per_page=1"))?;
        if comparison["ahead_by"].as_u64().unwrap_or(0) == 0 {
            return Err(Error::Changed);
        }
        Ok(NewPull {
            base,
            head,
            title,
            description,
            from,
            to,
        })
    }
    pub(super) fn create(&self, plan: NewPull) -> Result<u64> {
        if self.prepare(
            plan.base.clone(),
            plan.head.clone(),
            plan.title.clone(),
            plan.description.clone(),
        )? != plan
        {
            return Err(Error::Changed);
        }
        // Preserve existing reservation fingerprints for title-only requests.
        let mut payload = json!({"base":plan.base,"head":plan.head,"title":plan.title});
        if !plan.description.is_empty() {
            payload["body"] = json!(plan.description);
        }
        let response = self.submit("pulls".into(), Verb::Post, payload, "create", &plan)?;
        let n = response["number"].as_u64().ok_or(Error::Pending)?;
        let pull = self.detail(n, None).map_err(|_| Error::Pending)?;
        if response["id"] != pull.id
            || pull.title != plan.title
            || pull
                .body
                .as_deref()
                .unwrap_or_default()
                .replace("\r\n", "\n")
                != plan.description.replace("\r\n", "\n")
            || pull.head.sha != plan.from
            || pull.base.sha != plan.to
            || pull.head.branch != plan.head
            || pull.base.branch != plan.base
            || pull.revision().source != Some(self.project.repository)
        {
            return Err(Error::Pending);
        }
        Ok(n)
    }
    pub(super) fn send(
        &self,
        repo: &Repo,
        r: &Revision,
        intent: Intent,
        body: String,
        anchor: Option<Anchor>,
    ) -> Result<()> {
        use Intent::*;
        if body.len() > 32000
            || body.trim().is_empty() && !matches!(intent, Approve | Close | Reopen | Merge)
        {
            return Err(Error::Response);
        }
        let n = r.number;
        let root = format!("pulls/{n}");
        let (path, verb, value) = match intent {
            Comment => (
                format!("issues/{n}/comments"),
                Verb::Post,
                json!({"body":body}),
            ),
            Reply(id) => {
                let parent: Value = self.get(format!("pulls/comments/{id}"))?;
                if parent["id"] != id
                    || !parent["in_reply_to_id"].is_null()
                    || parent["pull_request_url"]
                        != format!("https://api.github.com/repos/{}/{root}", self.project.name)
                {
                    return Err(Error::Changed);
                }
                (
                    format!("{root}/comments/{id}/replies"),
                    Verb::Post,
                    json!({"body":body}),
                )
            }
            Inline => {
                let a = anchor.ok_or(Error::Changed)?;
                if !self
                    .files(n, a.page, &mut PageInfo::default())?
                    .iter()
                    .any(|f| f.accepts(&a))
                {
                    return Err(Error::Changed);
                }
                let side = if a.right { "RIGHT" } else { "LEFT" };
                let mut value =
                    json!({"body":body,"path":a.path,"commit_id":r.head,"side":side,"line":a.end});
                if a.start != a.end {
                    value["start_side"] = json!(side);
                    value["start_line"] = json!(a.start)
                }
                (format!("{root}/comments"), Verb::Post, value)
            }
            Approve | Changes | Review => {
                let event = match intent {
                    Approve => "APPROVE",
                    Changes => "REQUEST_CHANGES",
                    _ => "COMMENT",
                };
                (
                    format!("{root}/reviews"),
                    Verb::Post,
                    json!({"body":body,"commit_id":r.head,"event":event}),
                )
            }
            Close | Reopen => (
                root,
                Verb::Patch,
                json!({"state":if intent==Close{"closed"}else{"open"}}),
            ),
            Merge => (
                format!("{root}/merge"),
                Verb::Put,
                json!({"sha":r.head,"merge_method":"merge"}),
            ),
        };
        let pull = self.detail(n, Some(r))?;
        if pull.merged_at.is_some()
            || pull.state != if intent == Reopen { "closed" } else { "open" }
        {
            return Err(Error::Changed);
        }
        if matches!(intent, Changes | Approve)
            && pull
                .user
                .as_ref()
                .is_none_or(|u| u.id == self.project.account)
        {
            return Err(Error::Denied);
        }
        if intent == Merge && !can_merge(repo, &pull) {
            return Err(Error::Denied);
        }
        let expected = value.clone();
        let reply = self.submit(path, verb, value, intent.label(), r)?;
        match intent {
            Merge | Close | Reopen => {
                let after = self.detail(n, None).map_err(|_| Error::Pending)?;
                if after.id != r.id
                    || after.head.sha != r.head
                    || match intent {
                        Merge => {
                            reply["merged"] != true
                                || after.merged_at.is_none()
                                || !after
                                    .merge_commit_sha
                                    .is_some_and(|id| oid(&id) && reply["sha"] == id)
                        }
                        Close => after.state != "closed" || after.merged_at.is_some(),
                        _ => after.state != "open",
                    }
                {
                    return Err(Error::Pending);
                }
            }
            _ => {
                let id = reply["id"]
                    .as_u64()
                    .filter(|v| *v != 0)
                    .ok_or(Error::Pending)?;
                let verification = match intent {
                    Comment => format!("issues/comments/{id}"),
                    Inline | Reply(_) => format!("pulls/comments/{id}"),
                    _ => format!("pulls/{n}/reviews/{id}"),
                };
                let verified: Value = self.get(verification).map_err(|_| Error::Pending)?;
                if verified["id"] != id
                    || verified["user"]["id"] != self.project.account
                    || verified["body"]
                        .as_str()
                        .unwrap_or("")
                        .replace("\r\n", "\n")
                        != body.replace("\r\n", "\n")
                    || match intent {
                        Approve => verified["state"] != "APPROVED",
                        Changes => verified["state"] != "CHANGES_REQUESTED",
                        Review => verified["state"] != "COMMENTED",
                        Inline => ["path", "side", "line", "start_line"]
                            .iter()
                            .any(|k| verified[*k] != expected[*k]),
                        Reply(root) => verified["in_reply_to_id"] != root,
                        _ => false,
                    }
                    || matches!(intent, Approve | Changes | Review | Inline)
                        && verified["commit_id"] != r.head
                    || reply["user"]["id"] != self.project.account
                    || matches!(intent, Approve | Changes | Review | Inline)
                        && reply["commit_id"] != r.head
                {
                    return Err(Error::Pending);
                }
            }
        }
        Ok(())
    }
}
pub fn can_merge(repo: &Repo, p: &Pull) -> bool {
    repo.allow_merge_commit == Some(true)
        && repo
            .permissions
            .as_ref()
            .is_some_and(|v| v.push && !v.admin)
        && !repo.archived
        && !repo.disabled
        && p.state == "open"
        && p.draft == Some(false)
        && p.merged_at.is_none()
        && p.mergeable == Some(true)
        && p.mergeable_state.as_deref() == Some("clean")
}
