use super::*;
// Only fixed documents reach the GraphQL endpoint. All provider and user values are variables.
const LIST: &str = r#"query($owner:String!,$name:String!,$after:String){
 repository(owner:$owner,name:$name){id databaseId
 discussionCategories(first:25){nodes{id name}}
 discussions(first:15,after:$after){pageInfo{hasNextPage endCursor}
 nodes{id number updatedAt title author{login} category{id name} closed locked}}}}"#;
const DETAIL: &str = r#"query($owner:String!,$name:String!,$n:Int!,$after:String){
 repository(owner:$owner,name:$name){id databaseId
 discussion(number:$n){id number updatedAt title body author{login} category{id name} closed locked viewerCanUpdate
 comments(first:10,after:$after){pageInfo{hasNextPage endCursor}
 nodes{id author{login} updatedAt body isAnswer viewerCanMarkAsAnswer viewerCanUnmarkAsAnswer
 replies(first:5){pageInfo{hasNextPage} nodes{id author{login} updatedAt body}}}}}}}"#;
fn response(v: &Value) -> Result<&Value> {
    if v.get("errors").is_some() || !v["data"].is_object() {
        return Err(Error::Graph);
    }
    Ok(&v["data"])
}
fn next(v: &Value) -> Result<Option<String>> {
    match v["pageInfo"]["hasNextPage"].as_bool() {
        Some(false) => Ok(None),
        Some(true) => Ok(Some(required(&v["pageInfo"], "endCursor")?)),
        None => Err(Error::Graph),
    }
}
fn topic(p: &Project, v: &Value) -> Result<Topic> {
    Ok(Topic {
        key: Identity {
            kind: Kind::Discussion,
            repository: p.repository,
            number: v["number"].as_u64().ok_or(Error::Graph)?,
            node: required(v, "id")?,
            updated: required(v, "updatedAt")?,
        },
        title: required(v, "title")?,
        body: v["body"].as_str().unwrap_or("").into(),
        author: author(&v["author"]),
        closed: v["closed"].as_bool().ok_or(Error::Graph)?,
        locked: v["locked"].as_bool().ok_or(Error::Graph)?,
        category: Some(required(&v["category"], "name")?),
        labels: vec![],
        assignees: vec![],
        milestone: None,
        milestone_number: None,
        created: None,
        comments: vec![],
        partial: false,
    })
}
fn comment(v: &Value, parent: Option<String>) -> Result<Comment> {
    Ok(Comment {
        id: required(v, "id")?,
        author: author(&v["author"]),
        body: required(v, "body")?,
        updated: required(v, "updatedAt")?,
        answer: v["isAnswer"] == true,
        mark: v["viewerCanMarkAsAnswer"] == true,
        unmark: v["viewerCanUnmarkAsAnswer"] == true,
        parent,
    })
}
impl Session<'_> {
    fn graph(&self, doc: &str, n: u64, after: Option<String>) -> Result<Value> {
        let (owner, name) = self.project.name.split_once('/').ok_or(Error::Mismatch)?;
        let mut vars = json!({"owner":owner,"name":name,"after":after});
        if n > 0 {
            vars["n"] = json!(n)
        }
        let data: Value = self.call(
            String::new(),
            Some((Verb::Graph, json!({"query":doc,"variables":vars}))),
            &mut PageInfo::default(),
        )?;
        let mut repo = response(&data)?["repository"].clone();
        if repo["databaseId"] != self.project.repository {
            return Err(Error::Mismatch);
        }
        Ok(repo.take())
    }
    pub(super) fn discussions(&self, after: Option<String>) -> Result<Screen> {
        let repo = self.graph(LIST, 0, after)?;
        let page = &repo["discussions"];
        let mut rows = vec![];
        for v in nodes(&page["nodes"], 15)? {
            rows.push(topic(self.project, v)?)
        }
        let mut categories = vec![];
        for v in nodes(&repo["discussionCategories"]["nodes"], 25)? {
            categories.push((required(v, "id")?, required(v, "name")?))
        }
        Ok(Screen::List(rows, next(page)?, categories))
    }
    pub(super) fn discussion(
        &self,
        n: u64,
        after: Option<String>,
    ) -> Result<(Topic, Option<String>)> {
        let later = after.is_some();
        let repo = self.graph(DETAIL, n, after)?;
        let v = &repo["discussion"];
        let mut t = topic(self.project, v)?;
        let page = &v["comments"];
        let cursor = next(page)?;
        t.partial = later || cursor.is_some();
        for root in nodes(&page["nodes"], 10)? {
            let parent = comment(root, None)?;
            let id = parent.id.clone();
            t.comments.push(parent);
            let replies = &root["replies"];
            if replies["pageInfo"]["hasNextPage"] != false {
                t.partial = true
            }
            for reply in nodes(&replies["nodes"], 5)? {
                t.comments.push(comment(reply, Some(id.clone()))?)
            }
        }
        Ok((t, cursor))
    }
    pub(super) fn write_discussion(&self, d: &Draft) -> Result<u64> {
        use Operation::*;
        if d.body.trim().is_empty() && !matches!(d.op, Answer(..)) {
            return Err(Error::Response);
        }
        if matches!(d.op, New | Edit) && d.title.trim().is_empty() {
            return Err(Error::Response);
        }
        let (doc, input) = if let Some(key) = &d.target {
            let repo = self.graph(DETAIL, key.number, None)?;
            let v = &repo["discussion"];
            let t = topic(self.project, v)?;
            if t.key != *key || t.locked || t.closed {
                return Err(Error::Changed);
            }
            let parent = |id: &str| -> Result<&Value> {
                nodes(&v["comments"]["nodes"], 10)?
                    .iter()
                    .find(|v| v["id"] == id)
                    .ok_or(Error::Changed)
            };
            match &d.op {
                Edit if v["viewerCanUpdate"] == true => (
                    "mutation($input:UpdateDiscussionInput!){result:updateDiscussion(input:$input){discussion{id number}}}",
                    json!({"discussionId":key.node,"title":d.title,"body":d.body}),
                ),
                Comment | Reply(_) => {
                    let mut args = json!({"discussionId":key.node,"body":d.body});
                    if let Reply(id) = &d.op {
                        parent(id)?;
                        args["replyToId"] = json!(id)
                    }
                    (
                        "mutation($input:AddDiscussionCommentInput!){result:addDiscussionComment(input:$input){comment{id body discussion{id number}}}}",
                        args,
                    )
                }
                Answer(id, mark) => {
                    let c = parent(id)?;
                    let op = if *mark {
                        if c["viewerCanMarkAsAnswer"] != true {
                            return Err(Error::Denied);
                        }
                        "mutation($input:MarkDiscussionCommentAsAnswerInput!){result:markDiscussionCommentAsAnswer(input:$input){discussion{id number answer{id}}}}"
                    } else {
                        if c["viewerCanUnmarkAsAnswer"] != true {
                            return Err(Error::Denied);
                        }
                        "mutation($input:UnmarkDiscussionCommentAsAnswerInput!){result:unmarkDiscussionCommentAsAnswer(input:$input){discussion{id number answer{id}}}}"
                    };
                    (op, json!({"id":id}))
                }
                _ => return Err(Error::Denied),
            }
        } else {
            let repo = self.graph(LIST, 0, None)?;
            let category = d.category.as_ref().ok_or(Error::Response)?;
            if !nodes(&repo["discussionCategories"]["nodes"], 25)?
                .iter()
                .any(|v| v["id"] == *category)
            {
                return Err(Error::Changed);
            }
            (
                "mutation($input:CreateDiscussionInput!){result:createDiscussion(input:$input){discussion{id number}}}",
                json!({"repositoryId":required(&repo,"id")?,"categoryId":category,"title":d.title,"body":d.body}),
            )
        };
        let result = self.submit(
            String::new(),
            Verb::Graph,
            json!({"query":doc,"variables":{"input":input}}),
            d.op.label(),
            &d.target,
        )?;
        let value = &response(&result).map_err(|_| Error::Pending)?["result"];
        let posted = matches!(d.op, Comment | Reply(_));
        let discussion = if posted {
            &value["comment"]["discussion"]
        } else {
            &value["discussion"]
        };
        let n = discussion["number"].as_u64().ok_or(Error::Pending)?;
        let (actual, _) = self.discussion(n, None).map_err(|_| Error::Pending)?;
        if actual.key.node != discussion["id"]
            || d.target.as_ref().is_some_and(|k| k.node != actual.key.node)
        {
            return Err(Error::Pending);
        }
        let valid = match &d.op {
            New | Edit => actual.title == d.title && actual.body == d.body,
            Answer(id, mark) => actual
                .comments
                .iter()
                .any(|v| &v.id == id && v.answer == *mark),
            Comment | Reply(_) => actual.comments.iter().any(|c| {
                value["comment"]["id"] == c.id
                    && c.body == d.body
                    && match &d.op {
                        Reply(id) => c.parent.as_ref() == Some(id),
                        _ => c.parent.is_none(),
                    }
            }),
            _ => false,
        };
        if !valid {
            return Err(Error::Pending);
        }
        Ok(n)
    }
}
#[cfg(test)]
#[test]
fn partial_response_is_not_success() {
    assert!(response(&json!({"data":{"repository":{}},"errors":[{}]})).is_err());
    assert!(next(&json!({"pageInfo":{"hasNextPage":true}})).is_err())
}
