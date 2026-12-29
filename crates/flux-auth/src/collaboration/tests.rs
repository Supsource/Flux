use super::*;
use std::sync::Mutex;

fn project() -> Project {
    Project {
        account: 12,
        repository: 41,
        name: "example/atlas".into(),
    }
}
fn raw() -> Value {
    json!({"node_id":"I_4","number":4,"url":"https://api.github.com/repos/example/atlas/issues/4","title":"Restore selection after refresh","body":"## Steps\n- Select a tab\n- Refresh the workspace\n\nKeep the same tab selected.","state":"open","locked":false,"updated_at":"2026-12-01T12:00:00Z","labels":[{"name":"bug"}],"assignees":[{"login":"sample"}],"milestone":{"title":"Workspace"},"user":{"login":"alex"}})
}
fn discussion() -> Value {
    json!({"id":"D_9","number":9,"updatedAt":"2026-12-01T12:00:00Z","author":{"login":"sample"},"category":{"id":"C","name":"Help"},"closed":false,"locked":false,"viewerCanUpdate":true,"title":"How do I switch repositories?","body":"Is there a keyboard shortcut?","comments":{"pageInfo":{"hasNextPage":false},"nodes":[{"id":"R","body":"Use the command palette.","updatedAt":"today","author":{"login":"alex"},"viewerCanMarkAsAnswer":true,"replies":{"pageInfo":{"hasNextPage":false},"nodes":[{"id":"A","body":"That worked, thank you.","updatedAt":"today","author":{"login":"sample"}}]}}]}})
}
fn graph(d: Value) -> Value {
    json!({"data":{"repository":{"id":"Repo","databaseId":41,"discussion":d}}})
}
struct Mock(Mutex<std::collections::VecDeque<Value>>);
impl Http for Mock {
    fn send(&self, r: Request) -> Result<Zeroizing<Vec<u8>>> {
        let Request::Pull(_, call) = r else { panic!() };
        if call.path == "graphql" {
            let (Verb::Graph, body) = call.payload.unwrap() else {
                panic!()
            };
            assert!(body["variables"].is_object());
            assert!(!body["query"].as_str().unwrap().contains("private message"));
        } else {
            assert!(call.path.starts_with("repos/example/atlas/issues"))
        }
        let value = self.0.lock().unwrap().pop_front().ok_or(Error::Network)?;
        Ok(Zeroizing::new(serde_json::to_vec(&value).unwrap()))
    }
}
fn run(dir: &Path, values: Vec<Value>, test: impl FnOnce(Session)) {
    let mut service = Service::new(dir.join("fixture"));
    service.http = Box::new(Mock(Mutex::new(values.into())));
    test(Session {
        service: &service,
        token: "test",
        project: &project(),
        c: &Cancel::default(),
    })
}
fn identity() -> Identity {
    Identity {
        kind: Kind::Issue,
        repository: 41,
        number: 4,
        node: "I_4".into(),
        updated: "2026-12-01T12:00:00Z".into(),
    }
}
#[test]
fn filter_pulls_and_deduplicate() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pr = raw();
    pr["pull_request"] = json!({});
    run(tmp.path(), vec![json!([raw(), pr, raw()])], |s| {
        let Screen::List(rows, ..) = s.issue_list(Filter::All, 1, "alex").unwrap() else {
            panic!()
        };
        assert_eq!(rows.len(), 1);
        assert!(rows[0].matches("assignee:sample label:bug"));
    });
}
#[test]
fn write_confirmation_stale_and_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let mut draft = Draft::new(Kind::Issue);
    draft.title = "private message".into();
    draft.body = "body".into();
    let mut created = raw();
    created["title"] = json!(draft.title);
    created["body"] = json!(draft.body);
    run(tmp.path(), vec![created.clone(), created], |s| {
        assert_eq!(s.write_issue(&draft), Ok(4))
    });
    draft.target = Some(identity());
    draft.op = Operation::Comment;
    let mut moved = raw();
    moved["updated_at"] = json!("later");
    run(tmp.path(), vec![moved], |s| {
        assert_eq!(s.write_issue(&draft), Err(Error::Changed))
    });
    for _ in 0..2 {
        run(tmp.path(), vec![raw()], |s| {
            assert_eq!(s.write_issue(&draft), Err(Error::Pending))
        })
    }
    for f in std::fs::read_dir(tmp.path()).unwrap() {
        assert!(
            !std::fs::read_to_string(f.unwrap().path())
                .unwrap()
                .contains("private message")
        )
    }
}
#[test]
fn discussion_replies_and_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let d = discussion();
    let mut updated = d.clone();
    updated["comments"]["nodes"][0]["isAnswer"] = json!(true);
    run(
        tmp.path(),
        vec![
            graph(d.clone()),
            graph(d.clone()),
            json!({"data":{"result":{"discussion":{"number":9,"id":"D_9"}}}}),
            graph(updated),
        ],
        |s| {
            let (t, _) = s.discussion(9, None).unwrap();
            assert_eq!(t.comments[1].parent.as_deref(), Some("R"));
            let mut plan = Draft::new(Kind::Discussion);
            plan.op = Operation::Answer("R".into(), true);
            plan.target = Some(t.key);
            assert_eq!(s.write_discussion(&plan), Ok(9))
        },
    );
    let mut other = graph(d);
    other["data"]["repository"]["databaseId"] = json!(777);
    run(tmp.path(), vec![other], |s| {
        assert!(matches!(s.discussion(9, None), Err(Error::Mismatch)))
    })
}
#[test]
fn drafts_preserve_newer_and_wrong_account() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("local");
    let mut draft = Draft::new(Kind::Discussion);
    draft.body = "private message".into();
    Archive::update(&path, &project(), 0, Some(draft)).unwrap();
    assert!(matches!(
        Archive::update(&path, &project(), 0, None),
        Err(Error::Changed)
    ));
    let mut other = project();
    other.account += 1;
    assert!(Archive::read(&path, &other).is_err());
    assert_eq!(
        Archive::read(&path, &project())
            .unwrap()
            .draft
            .unwrap()
            .body,
        "private message"
    );
    Archive::update(&path, &project(), 1, None).unwrap();
    std::fs::write(&path, b"new-format").unwrap();
    assert!(Archive::update(&path, &project(), 2, None).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"new-format");
}

#[test]
fn cache_clear_keeps_unsent_draft() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("state");
    Archive::update(&path, &project(), 0, Some(Draft::new(Kind::Issue))).unwrap();
    run(tmp.path(), vec![json!([raw()])], |s| {
        let Screen::List(rows, ..) = s.issue_list(Filter::All, 1, "alex").unwrap() else {
            panic!()
        };
        Archive::remember(&path, &project(), &rows[0]).unwrap();
    });
    assert_eq!(Archive::read(&path, &project()).unwrap().recent.len(), 1);
    Archive::clear_recent(&path, &project()).unwrap();
    let state = Archive::read(&path, &project()).unwrap();
    assert!(state.recent.is_empty() && state.draft.is_some());
}
#[test]
fn verify_metadata_replacements() {
    let tmp = tempfile::tempdir().unwrap();
    for (op, field, body, value) in [
        (Operation::Milestone, "milestone", "3", json!({"number":3})),
        (
            Operation::Assignees,
            "assignees",
            "bob",
            json!([{"login":"bob"}]),
        ),
        (Operation::Labels, "labels", "ui", json!([{"name":"ui"}])),
    ] {
        let mut next = raw();
        next[field] = value;
        let mut d = Draft::new(Kind::Issue);
        d.target = Some(identity());
        d.op = op;
        d.body = body.into();
        run(tmp.path(), vec![raw(), next.clone(), next], |s| {
            assert_eq!(s.write_issue(&d), Ok(4))
        });
    }
}

#[test]
fn account_filters_and_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let mut row = raw();
    row["created_at"] = json!("2025-04-07T00:00:00Z");
    row["milestone"]["number"] = json!(7);
    run(dir.path(), vec![json!([row])], |s| {
        assert!(matches!(
            s.issue_list(Filter::Assigned, 1, "alex&creator=other"),
            Err(Error::Mismatch)
        ));
        let Screen::List(rows, ..) = s.issue_list(Filter::Created, 1, "alex").unwrap() else {
            panic!()
        };
        assert!(rows[0].matches("author:alex created:2025-04 milestone:7 updated:2026"));
        assert!(!rows[0].matches("author:alex milestone:8"));
    });
}
#[test]
fn comma_labels_cannot_be_silently_split() {
    let dir = tempfile::tempdir().unwrap();
    let mut row = raw();
    row["labels"] = json!([{"name":"a,b"}]);
    let mut d = Draft::new(Kind::Issue);
    d.target = Some(identity());
    d.op = Operation::Labels;
    d.body = "a,b".into();
    run(dir.path(), vec![row], |s| {
        assert_eq!(s.write_issue(&d), Err(Error::Changed))
    });
}
