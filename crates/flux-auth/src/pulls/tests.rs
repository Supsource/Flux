use super::*;
use std::sync::Mutex;

fn project() -> Project {
    Project {
        account: 1,
        repository: 22,
        name: "example/atlas".into(),
    }
}
fn tip(name: &str, letter: &str) -> Value {
    json!({"sha":letter.repeat(40),"ref":name,"repo":{"id":22,"full_name":"example/atlas"}})
}
fn pull() -> Value {
    json!({"id":314,"number":27,"title":"Keep repository tabs in workspace order","body":"Preserve the active repository while moving tabs. Includes a regression test for reopening a workspace.","user":{"login":"fixture","id":4},"state":"open","draft":false,"mergeable":true,"mergeable_state":"clean","base":tip("main","a"),"head":tip("tab-order","b"),"changed_files":1,"commits":2,"additions":3,"deletions":1})
}
fn file() -> File {
    File{filename:"src/tabs.rs".into(),previous_filename:None,status:"modified".into(),additions:3,deletions:1,patch:Some("@@ -8,4 +8,6 @@ impl Workspace {\n     fn move_tab(&mut self, from: usize, to: usize) {\n-        self.tabs.swap(from, to);\n+        let active = self.active;\n+        self.tabs.insert(to, self.tabs.remove(from));\n+        self.active = active;\n     }\n }".into())}
}
fn repo() -> Repo {
    serde_json::from_value(json!({"id":22,"full_name":"example/atlas","private":true,"owner":{"id":5,"login":"example","type":"Organization"},"archived":false,"disabled":false,"fork":false,"allow_merge_commit":true,"permissions":{"admin":false,"push":true,"pull":true}})).unwrap()
}
fn rev() -> Revision {
    serde_json::from_value::<Pull>(pull()).unwrap().revision()
}
#[test]
fn patch_offsets_range_and_incomplete() {
    let mut f = file();
    let a = f.anchor(1, 3, 5).unwrap();
    assert!(a.right && a.start == 9 && a.end == 11 && f.accepts(&a));
    assert!(!f.anchor(1, 2, 2).unwrap().right);
    assert!(f.anchor(1, 2, 3).is_none() && f.anchor(1, 0, 1).is_none());
    f.patch = Some("@@ -0,0 +1 @@\n+new".into());
    assert!(f.lines().is_none());
    f.additions = 1;
    f.deletions = 0;
    assert_eq!(f.lines().unwrap()[1].number, 1);
    for bad in [
        "@@ -0,0 +1,2 @@\n+one",
        "@@ -0,0 +4294967295 @@\n+one",
        "@@ -0,0 +1 @@\n!bad",
    ] {
        f.patch = Some(bad.into());
        assert!(f.lines().is_none())
    }
    f.patch = None;
    assert!(f.lines().is_none());
}
struct Fake(Mutex<std::collections::VecDeque<Value>>);
impl Http for Fake {
    fn send(&self, r: Request) -> Result<Zeroizing<Vec<u8>>> {
        let Request::Pull(_, call) = r else { panic!() };
        assert!(call.path.starts_with("repos/example/atlas/"));
        if let Some((verb, value)) = call.payload {
            if matches!(verb, Verb::Put) {
                assert_eq!(value["sha"], "b".repeat(40));
                assert_eq!(value["merge_method"], "merge")
            }
            if call.path.ends_with("/comments") && value["path"].is_string() {
                assert_eq!(value["start_line"], 9);
                assert_eq!(value["line"], 11);
                assert_eq!(value["side"], "RIGHT");
            }
        }
        let v = self.0.lock().unwrap().pop_front().ok_or(Error::Network)?;
        Ok(Zeroizing::new(serde_json::to_vec(&v).unwrap()))
    }
}
fn with(dir: &Path, data: Vec<Value>, f: impl FnOnce(&Session)) {
    let mut service = Service::new(dir.join("mock"));
    service.http = Box::new(Fake(Mutex::new(data.into())));
    f(&Session {
        service: &service,
        project: &project(),
        token: "fixture",
        c: &Cancel::default(),
    })
}
#[test]
fn stale_identity_and_merge_policy() {
    let temp = tempfile::tempdir().unwrap();
    let mut changed = pull();
    changed["head"] = tip("tab-order", "c");
    let mut wrong = pull();
    wrong["base"]["repo"]["id"] = json!(17);
    with(temp.path(), vec![changed, wrong], |s| {
        assert_eq!(
            s.send(&repo(), &rev(), Intent::Approve, "".into(), None),
            Err(Error::Changed)
        );
        assert!(matches!(s.detail(27, None), Err(Error::Mismatch)));
    });
    let p: Pull = serde_json::from_value(pull()).unwrap();
    let mut r = repo();
    assert!(can_merge(&r, &p));
    r.permissions.as_mut().unwrap().admin = true;
    assert!(!can_merge(&r, &p));
}
#[test]
fn merge_response_must_match() {
    for valid in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let mut after = pull();
        after["merged_at"] = json!("now");
        after["merge_commit_sha"] = json!("c".repeat(40));
        let result = json!({"merged":true,"sha":if valid{"c".repeat(40)}else{"d".repeat(40)}});
        with(temp.path(), vec![pull(), result, after], |s| {
            assert_eq!(
                s.send(&repo(), &rev(), Intent::Merge, String::new(), None),
                if valid { Ok(()) } else { Err(Error::Pending) }
            )
        })
    }
}
#[test]
fn lost_response_blocks_replay() {
    let tmp = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        with(tmp.path(), vec![pull()], |s| {
            assert_eq!(
                s.send(
                    &repo(),
                    &rev(),
                    Intent::Comment,
                    "private text".into(),
                    None
                ),
                Err(Error::Pending)
            )
        })
    }
    let items: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(items.len(), 1);
    assert!(
        !std::fs::read_to_string(items[0].as_ref().unwrap().path())
            .unwrap()
            .contains("private text")
    );
}
#[test]
fn drafts_are_scoped_and_preserve_stale_content() {
    let tmp = tempfile::tempdir().unwrap();
    let mut draft = Draft {
        revision: rev(),
        body: "Local only".into(),
        anchor: file().anchor(1, 3, 5),
        updated: 0,
    };
    with(tmp.path(), vec![], |s| {
        s.save(&rev(), Some(&draft)).unwrap();
        let mut other = project();
        other.account += 1;
        assert!(
            Session {
                project: &other,
                ..*s
            }
            .load_draft(&rev())
            .unwrap()
            .is_none()
        );
    });
    with(tmp.path(), vec![], |s| {
        draft.revision.head = "d".repeat(40);
        assert_eq!(s.save(&draft.revision, Some(&draft)), Err(Error::Changed));
        assert_eq!(s.load_draft(&rev()).unwrap().unwrap().body, "Local only");
        s.save(&rev(), None).unwrap();
        assert!(s.load_draft(&rev()).unwrap().is_none())
    });
}
#[test]
fn verified_inline_submission() {
    let f = file();
    let a = f.anchor(1, 3, 5);
    let files = json!([{"filename":f.filename,"patch":f.patch,"additions":3,"deletions":1,"status":"modified"}]);
    let tmp = tempfile::tempdir().unwrap();
    let reply = json!({"id":8,"commit_id":rev().head,"user":{"id":1},"body":"comment","path":"src/tabs.rs","line":11,"side":"RIGHT","start_line":9});
    with(tmp.path(), vec![files, pull(), reply.clone(), reply], |s| {
        s.send(&repo(), &rev(), Intent::Inline, "comment".into(), a)
            .unwrap()
    })
}

#[test]
fn create_checks_published_tips_and_verifies_result() {
    let dir = tempfile::tempdir().unwrap();
    let refs = vec![
        json!({"ref":"refs/heads/tab-order","object":{"sha":rev().head}}),
        json!({"ref":"refs/heads/main","object":{"sha":rev().base}}),
        json!({"ahead_by":1}),
    ];
    let mut replies = refs.clone();
    replies.extend(refs.clone());
    let mut opened = pull();
    opened["title"] = json!("Review");
    opened["body"] = json!("Related to #4");
    replies.extend([opened.clone(), opened]);
    with(dir.path(), replies, |s| {
        let plan = s
            .prepare(
                "main".into(),
                "tab-order".into(),
                "Review".into(),
                "Related to #4".into(),
            )
            .unwrap();
        assert_eq!(s.create(plan), Ok(27));
        assert!(
            s.prepare(
                "../main".into(),
                "head".into(),
                "title".into(),
                String::new()
            )
            .is_err()
        );
    });
    with(dir.path(), refs, |s| {
        let changed = NewPull {
            description: String::new(),
            title: "Review".into(),
            head: "tab-order".into(),
            base: "main".into(),
            from: "f".repeat(40),
            to: rev().base,
        };
        assert_eq!(s.create(changed), Err(Error::Changed));
    })
}
#[test]
fn review_and_reply_verification() {
    let dir = tempfile::tempdir().unwrap();
    let parent =
        json!({"id":99,"pull_request_url":"https://api.github.com/repos/example/atlas/pulls/27"});
    for (action, state) in [
        (Intent::Approve, "APPROVED"),
        (Intent::Changes, "CHANGES_REQUESTED"),
        (Intent::Review, "COMMENTED"),
        (Intent::Reply(99), ""),
        (Intent::Comment, ""),
    ] {
        let posted = json!({"user":{"id":1},"body":"feedback","id":100,"state":state,"in_reply_to_id":99,"commit_id":rev().head});
        let mut replies = vec![pull(), posted.clone(), posted];
        if matches!(action, Intent::Reply(_)) {
            replies.insert(0, parent.clone())
        }
        with(dir.path(), replies, |s| {
            s.send(&repo(), &rev(), action, "feedback".into(), None)
                .unwrap()
        })
    }
}
#[test]
fn split_projections_and_states() {
    let mut f = file();
    let patch = Patch::prepare(&f);
    assert_eq!(patch.split[2], [Some(2), Some(3)]);
    assert_eq!(patch.split[3], [None, Some(4)]);
    f.previous_filename = Some("src/old.rs".into());
    assert_eq!(f.anchor(1, 1, 1).unwrap().path, "src/tabs.rs");
    let mut p: Pull = serde_json::from_value(pull()).unwrap();
    assert_eq!(p.status(), "Open");
    p.draft = Some(true);
    assert_eq!(p.status(), "Draft");
    p.state = "closed".into();
    assert_eq!(p.status(), "Closed");
    p.merged_at = Some("now".into());
    assert_eq!(p.status(), "Merged")
}
