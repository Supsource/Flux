use super::*;
use std::collections::VecDeque;
struct Mock(Mutex<VecDeque<Value>>);
impl Http for Mock {
    fn send(&self, r: Request) -> Result<Zeroizing<Vec<u8>>> {
        let path = match r {
            Request::Pull(_, call) => call.path,
            Request::Download(_, path, _) => path,
            Request::Upload(_, path, data) => {
                assert_eq!(data, b"abc");
                path
            }
            _ => panic!("unexpected request"),
        };
        assert!(path.starts_with("repos/demo/atlas/"));
        let value = self.0.lock().unwrap().pop_front().ok_or(Error::Network)?;
        Ok(Zeroizing::new(if let Some(s) = value.as_str() {
            s.as_bytes().to_vec()
        } else {
            serde_json::to_vec(&value).unwrap()
        }))
    }
}
fn project() -> Project {
    Project {
        account: 7,
        repository: 9,
        name: "demo/atlas".into(),
    }
}
fn fixture(dir: &Path, values: Vec<Value>, f: impl FnOnce(&Session)) {
    let mut service = Service::new(dir.join("fixture"));
    service.http = Box::new(Mock(Mutex::new(values.into())));
    f(&Session {
        service: &service,
        project: &project(),
        token: "fixture",
        c: &Cancel::default(),
    })
}
fn run() -> Value {
    json!({"repository":{"id":9},"id":88,"workflow_id":23,"head_sha":"a".repeat(40),"run_attempt":2,"run_number":44,"status":"completed","conclusion":"failure","name":"Build"})
}
fn key() -> Run {
    Run {
        repository: 9,
        id: 88,
        workflow: 23,
        attempt: 2,
        sha: "a".repeat(40),
        status: "completed".into(),
        conclusion: Some("failure".into()),
    }
}
fn job() -> Value {
    json!({"id":90,"run_id":88,"name":"Build","head_sha":"a".repeat(40),"run_attempt":2,"status":"completed","steps":[{"name":"Compile","number":1,"conclusion":"failure"}]})
}
#[test]
fn workflow_attempt_steps_and_logs() {
    let tmp = tempfile::tempdir().unwrap();
    fixture(
        tmp.path(),
        vec![
            json!({"workflows":[{"name":"Build","state":"active","id":23,"path":"ci.yml"}]}),
            json!({"workflow_runs":[run()]}),
            run(),
            run(),
            json!({"jobs":[job()]}),
            job(),
            job(),
            json!("line one\n##[error] failure"),
        ],
        |s| {
            for route in [
                Route::Workflows,
                Route::Runs(Some(23), None),
                Route::Attempt(key()),
                Route::Jobs(key()),
                Route::Job(key(), 90),
            ] {
                assert!(!s.actions(route, 1, true).unwrap().rows.is_empty())
            }
            assert_eq!(
                s.actions(Route::Logs(key(), 90), 1, false)
                    .unwrap()
                    .logs
                    .unwrap()
                    .len(),
                2
            );
        },
    );
}
#[test]
fn stale_attempt_wrong_repository_and_permission() {
    let tmp = tempfile::tempdir().unwrap();
    let mut newer = run();
    newer["run_attempt"] = json!(3);
    let mut other = run();
    other["repository"]["id"] = json!(1);
    fixture(tmp.path(), vec![newer, other, run()], |s| {
        assert!(matches!(
            s.control(&key(), Control::Failed, true),
            Err(Error::Changed)
        ));
        assert!(matches!(
            s.actions(Route::Attempt(key()), 1, true),
            Err(Error::Mismatch)
        ));
        assert!(
            s.actions(Route::Attempt(key()), 1, false)
                .unwrap()
                .rows
                .iter()
                .all(|r| !matches!(r.choice, Some(Choice::Control(..))))
        );
    });
}
#[test]
fn rerun_reservation_survives_restart() {
    let tmp = tempfile::tempdir().unwrap();
    for control in [Control::Failed, Control::Rerun] {
        fixture(tmp.path(), vec![run(), run()], |s| {
            assert!(s.control(&key(), control, false).unwrap().confirm.is_some());
            assert!(matches!(
                s.control(&key(), control, true),
                Err(Error::Pending)
            ))
        });
    }
    assert_eq!(tmp.path().read_dir().unwrap().count(), 1);
}
#[test]
fn cancel_only_acknowledges_acceptance() {
    let tmp = tempfile::tempdir().unwrap();
    let mut active = run();
    active["status"] = json!("in_progress");
    active["conclusion"] = Value::Null;
    let mut r = key();
    r.status = "in_progress".into();
    r.conclusion = None;
    fixture(tmp.path(), vec![active, json!({})], |s| {
        assert_eq!(
            s.control(&r, Control::Cancel, true).unwrap().title,
            "Request accepted"
        )
    });
}
fn release() -> Value {
    json!({"id":21,"tag_name":"v1","draft":true,"immutable":false,"updated_at":"today","name":"Test","body":"private notes","prerelease":false,"assets":[]})
}
fn tag() -> Value {
    json!({"ref":"refs/tags/v1","object":{"type":"commit","sha":"a".repeat(40)}})
}
#[test]
fn draft_storage_and_conflicts() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("draft");
    let p = project();
    let mut d = Draft::default();
    d.title = "Private".into();
    releases::local(&path, &p, Some((0, Some(d)))).unwrap();
    assert!(matches!(
        releases::local(&path, &p, Some((0, None))),
        Err(Error::Changed)
    ));
    let mut other = project();
    other.account = 8;
    assert!(matches!(
        releases::local(&path, &other, None),
        Err(Error::Mismatch)
    ));
    assert_eq!(
        releases::local(&path, &p, None)
            .unwrap()
            .draft
            .unwrap()
            .title,
        "Private"
    );
    releases::local(&path, &p, Some((1, None))).unwrap();
    std::fs::write(&path, "newer format").unwrap();
    assert!(releases::local(&path, &p, Some((2, None))).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"newer format");
}
#[test]
fn hosted_draft_rechecks_tag_and_confirms() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = Draft::default();
    d.tag = "v1".into();
    d.title = "Test".into();
    d.notes = "private notes".into();
    fixture(
        tmp.path(),
        vec![tag(), tag(), release(), release(), tag()],
        |s| {
            let plan = s.release_change(&d, false, false).unwrap().confirm.unwrap();
            let Mutation::Release(review, false) = &plan.action else {
                panic!()
            };
            assert_eq!(
                s.release_change(review, false, true).unwrap().title,
                "Release verified"
            )
        },
    );
    for entry in tmp.path().read_dir().unwrap() {
        assert!(
            !std::fs::read_to_string(entry.unwrap().path())
                .unwrap()
                .contains("private notes")
        )
    }
    let mut moved = tag();
    moved["object"]["sha"] = json!("c".repeat(40));
    fixture(tmp.path(), vec![tag(), moved], |s| {
        let plan = s.release_change(&d, false, false).unwrap().confirm.unwrap();
        let Mutation::Release(review, false) = &plan.action else {
            panic!()
        };
        assert!(matches!(
            s.release_change(review, false, true),
            Err(Error::Changed)
        ));
    });
}
#[test]
fn artifact_and_release_asset_destinations() {
    let tmp = tempfile::tempdir().unwrap();
    for artifact in [true, false] {
        let item = json!({"id":21,"name":"../../test","size":3,"size_in_bytes":3,"state":"uploaded","workflow_run":{"id":88},"expired":false});
        fixture(tmp.path(), vec![item.clone(), json!("abc")], |s| {
            let mut page = Page::new("test", "");
            page.file(&item, 9, 88, artifact).unwrap();
            let Some(Choice::Download(f)) = &page.rows[0].choice else {
                panic!()
            };
            s.download(f, tmp.path()).unwrap();
            let name = if artifact {
                "artifact-21.zip"
            } else {
                "asset-21.bin"
            };
            assert_eq!(std::fs::read(tmp.path().join(name)).unwrap(), b"abc")
        });
    }
}
#[test]
fn upload_rechecks_bytes_and_verifies_digest() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("notes.txt");
    std::fs::write(&file, "abc").unwrap();
    let mut after = release();
    after["assets"] = json!([{"id":33,"state":"uploaded","name":"notes.txt","size":3,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]);
    fixture(
        tmp.path(),
        vec![release(), release(), release(), json!({"id":33}), after],
        |s| {
            let plan = s.upload(21, &file, None).unwrap().confirm.unwrap();
            let Mutation::Upload(id, stamp, path, name, size, hash) = &plan.action else {
                panic!()
            };
            let review = Some((stamp, name, *size, hash));
            std::fs::write(path, "def").unwrap();
            assert!(matches!(s.upload(*id, path, review), Err(Error::Changed)));
            std::fs::write(path, "abc").unwrap();
            assert_eq!(
                s.upload(*id, path, review).unwrap().title,
                "Upload verified"
            )
        },
    );
}
#[test]
fn rule_inspection_has_no_mutations() {
    let tmp = tempfile::tempdir().unwrap();
    fixture(
        tmp.path(),
        vec![json!([{"name":"Require review","target":"branch","enforcement":"active"}])],
        |s| {
            let page = s.actions(Route::Rules, 1, true).unwrap();
            assert_eq!(page.rows[0].title, "Require review");
            assert!(page.confirm.is_none())
        },
    );
}
#[test]
fn generated_notes_are_just_text_and_require_existing_commit_tag() {
    let tmp = tempfile::tempdir().unwrap();
    let mut annotated = tag();
    annotated["object"]["type"] = json!("tag");
    fixture(
        tmp.path(),
        vec![annotated, tag(), json!({"body":"Generated notes"})],
        |s| {
            assert!(matches!(s.generate_notes("../bad"), Err(Error::Name)));
            assert!(matches!(s.generate_notes("v1"), Err(Error::Changed)));
            assert_eq!(
                s.generate_notes("v1").unwrap().description,
                "Generated notes"
            );
        },
    );
    assert_eq!(tmp.path().read_dir().unwrap().count(), 0);
}
#[test]
fn release_publication_requires_unchanged_hosted_draft() {
    let tmp = tempfile::tempdir().unwrap();
    let mut moved = release();
    moved["updated_at"] = json!("later");
    let mut published = release();
    published["draft"] = json!(false);
    fixture(
        tmp.path(),
        vec![
            release(),
            release(),
            tag(),
            moved,
            release(),
            tag(),
            published.clone(),
            published,
            tag(),
        ],
        |s| {
            let page = s.releases(Route::Release(21), 1, true).unwrap();
            let d = page
                .rows
                .into_iter()
                .find_map(|r| {
                    if let Some(Choice::Publish(d)) = r.choice {
                        Some(d)
                    } else {
                        None
                    }
                })
                .unwrap();
            let plan = s.release_change(&d, true, false).unwrap().confirm.unwrap();
            let Mutation::Release(d, true) = &plan.action else {
                panic!()
            };
            assert!(matches!(
                s.release_change(d, true, true),
                Err(Error::Changed)
            ));
            assert_eq!(
                s.release_change(d, true, true).unwrap().title,
                "Release verified"
            );
        },
    );
}
#[test]
fn annotations_never_follow_arbitrary_urls() {
    let tmp = tempfile::tempdir().unwrap();
    let mut j = job();
    j["check_run_url"] = json!("https://example.org/check-runs/42");
    fixture(tmp.path(), vec![j], |s| {
        assert!(matches!(
            s.actions(Route::Annotations(key(), 90), 1, false),
            Err(Error::Mismatch)
        ))
    });
}
