use super::*;
fn issue(v: &Value, p: &Project) -> Result<Topic> {
    let number = v["number"]
        .as_u64()
        .filter(|n| *n != 0)
        .ok_or(Error::Response)?;
    let url = format!("https://api.github.com/repos/{}/issues/{number}", p.name);
    if v.get("pull_request").is_some()
        || !v["url"]
            .as_str()
            .is_some_and(|s| url.eq_ignore_ascii_case(s))
    {
        return Err(Error::Mismatch);
    }
    let names = |field: &str, key: &str| -> Result<Vec<String>> {
        nodes(&v[field], 256)?
            .iter()
            .map(|v| required(v, key))
            .collect()
    };
    Ok(Topic {
        key: Identity {
            kind: Kind::Issue,
            repository: p.repository,
            number,
            node: required(v, "node_id")?,
            updated: required(v, "updated_at")?,
        },
        title: required(v, "title")?,
        body: v["body"].as_str().unwrap_or("").into(),
        author: author(&v["user"]),
        closed: v["state"] == "closed",
        locked: v["locked"].as_bool().unwrap_or(true),
        labels: names("labels", "name")?,
        assignees: names("assignees", "login")?,
        created: v["created_at"].as_str().map(String::from),
        milestone_number: v["milestone"]["number"].as_u64(),
        milestone: v["milestone"]["title"].as_str().map(String::from),
        category: None,
        comments: vec![],
        partial: false,
    })
}
fn labels(text: &str) -> Result<Vec<&str>> {
    if text.trim().is_empty() {
        return Ok(vec![]);
    }
    let parts = text.split(',').map(str::trim).collect::<Vec<_>>();
    if parts.len() > 30
        || parts
            .iter()
            .any(|s| s.is_empty() || s.len() > 100 || s.chars().any(char::is_control))
    {
        return Err(Error::Response);
    }
    Ok(parts)
}
fn patch(d: &Draft) -> Result<Value> {
    use Operation::*;
    Ok(match d.op {
        New | Edit if !d.title.trim().is_empty() => json!({"title":d.title,"body":d.body}),
        Comment | EditComment(..) if !d.body.trim().is_empty() => json!({"body":d.body}),
        State(closed) => json!({"state":if closed{"closed"}else{"open"}}),
        Labels => json!({"labels":labels(&d.body)?}),
        Assignees => json!({"assignees":labels(&d.body)?}),
        Milestone if d.body.trim().is_empty() => json!({"milestone":null}),
        Milestone => json!({"milestone":d.body.trim().parse::<u64>().map_err(|_|Error::Response)?}),
        _ => return Err(Error::Response),
    })
}
fn applied(v: &Value, changes: &Value) -> bool {
    changes.as_object().is_some_and(|fields| {
        fields.iter().all(|(k, want)| match k.as_str() {
            "labels" | "assignees" => {
                let key = if k == "labels" { "name" } else { "login" };
                v[k].as_array()
                    .zip(want.as_array())
                    .is_some_and(|(actual, expected)| {
                        actual.len() == expected.len()
                            && actual.iter().all(|a| expected.iter().any(|b| a[key] == *b))
                    })
            }
            "milestone" => {
                if want.is_null() {
                    v[k].is_null()
                } else {
                    v[k]["number"] == *want
                }
            }
            "body" => {
                v[k].as_str().unwrap_or("").replace("\r\n", "\n")
                    == want.as_str().unwrap_or("").replace("\r\n", "\n")
            }
            _ => v[k] == *want,
        })
    })
}
impl Session<'_> {
    pub(super) fn issue_list(&self, f: Filter, page: u16, login: &str) -> Result<Screen> {
        let state = match f {
            Filter::Open | Filter::Assigned | Filter::Created => "open",
            Filter::Closed => "closed",
            Filter::All => "all",
        };
        let account = match f {
            Filter::Assigned | Filter::Created => {
                if login.is_empty()
                    || !login
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err(Error::Mismatch);
                }
                let key = if f == Filter::Assigned {
                    "assignee"
                } else {
                    "creator"
                };
                format!("&{key}={login}")
            }
            _ => String::new(),
        };
        let mut info = PageInfo::default();
        let data: Value = self.call(
            format!(
                "issues?state={state}{account}&sort=updated&direction=desc&per_page=20&page={page}"
            ),
            None,
            &mut info,
        )?;
        let mut rows = Vec::new();
        for v in nodes(&data, 20)? {
            if v.get("pull_request").is_some() {
                continue;
            }
            let topic = issue(v, self.project)?;
            if !rows.iter().any(|t: &Topic| t.key.node == topic.key.node) {
                rows.push(topic)
            }
        }
        Ok(Screen::List(rows, info.next.then(String::new), vec![]))
    }
    pub(super) fn issue(&self, n: u64, page: u16) -> Result<(Topic, Option<String>)> {
        let mut t = issue(&self.get(format!("issues/{n}"))?, self.project)?;
        if t.key.number != n {
            return Err(Error::Mismatch);
        }
        let mut info = PageInfo::default();
        let data: Value = self.call(
            format!("issues/{n}/comments?per_page=20&page={page}"),
            None,
            &mut info,
        )?;
        for v in nodes(&data, 20)? {
            t.comments.push(Comment {
                id: v["id"].as_u64().ok_or(Error::Response)?.to_string(),
                body: required(v, "body")?,
                updated: required(v, "updated_at")?,
                author: author(&v["user"]),
                ..Default::default()
            })
        }
        t.partial = page > 1 || info.next;
        Ok((t, info.next.then(String::new)))
    }
    pub(super) fn write_issue(&self, d: &Draft) -> Result<u64> {
        let changes = patch(d)?;
        let mut path = "issues".to_string();
        let mut verb = Verb::Post;
        let mut editing = None;
        if let Some(key) = &d.target {
            path = format!("issues/{}", key.number);
            verb = Verb::Patch;
            if let Operation::EditComment(id, updated) = &d.op {
                let id = id.parse::<u64>().map_err(|_| Error::Response)?;
                let v: Value = self.get(format!("issues/comments/{id}"))?;
                if v["user"]["id"] != self.project.account
                    || v["updated_at"] != *updated
                    || v["issue_url"]
                        != format!("https://api.github.com/repos/{}/{path}", self.project.name)
                {
                    return Err(Error::Changed);
                }
                editing = Some(id)
            }
            let current: Value = self.get(path.clone())?;
            let t = issue(&current, self.project)?;
            if d.op == Operation::Labels && t.labels.iter().any(|s| s.contains(',')) {
                return Err(Error::Changed);
            }
            if t.key != *key
                || t.locked
                || matches!(d.op,Operation::State(state) if state==t.closed)
            {
                return Err(Error::Changed);
            }
            if let Some(id) = editing {
                path = format!("issues/comments/{id}")
            } else if d.op == Operation::Comment {
                path.push_str("/comments");
                verb = Verb::Post
            }
        }
        let response = self.submit(path, verb, changes.clone(), d.op.label(), &d.target)?;
        if matches!(d.op, Operation::Comment | Operation::EditComment(..)) {
            let id = response["id"].as_u64().ok_or(Error::Pending)?;
            let n = d.target.as_ref().ok_or(Error::Pending)?.number;
            let actual: Value = self
                .get(format!("issues/comments/{id}"))
                .map_err(|_| Error::Pending)?;
            if editing.is_some_and(|v| v != id)
                || actual["id"] != id
                || actual["user"]["id"] != self.project.account
                || actual["issue_url"]
                    != format!(
                        "https://api.github.com/repos/{}/issues/{n}",
                        self.project.name
                    )
                || !applied(&actual, &changes)
            {
                return Err(Error::Pending);
            }
            return Ok(n);
        }
        let n = response["number"].as_u64().ok_or(Error::Pending)?;
        let actual: Value = self
            .get(format!("issues/{n}"))
            .map_err(|_| Error::Pending)?;
        let result = issue(&actual, self.project).map_err(|_| Error::Pending)?;
        if result.key.number != n
            || response["node_id"] != result.key.node
            || d.target.as_ref().is_some_and(|v| v.node != result.key.node)
            || !applied(&actual, &changes)
        {
            return Err(Error::Pending);
        }
        Ok(n)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_pulls_and_checks_metadata() {
        let p = Project {
            account: 1,
            repository: 42,
            name: "demo/test".into(),
        };
        let mut v = json!({"number":7,"node_id":"I","url":"https://api.github.com/repos/demo/test/issues/7","title":"Fix scroll","updated_at":"now","labels":[{"name":"bug"}],"assignees":[]});
        let t = issue(&v, &p).unwrap();
        assert!(t.matches("label:bug scroll"));
        assert_eq!(t.suggestion(), "issue-7-fix-scroll");
        assert!(!applied(&v, &json!({"labels":["other"]})));
        assert!(applied(&v, &json!({"labels":["bug"]})));
        v["pull_request"] = json!({});
        assert!(issue(&v, &p).is_err());
    }
}
