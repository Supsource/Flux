use super::*;
#[path = "../../../../flux-git/tests/support/mod.rs"]
mod support;
use flux_git::{Repository, advanced::stacks::Edit};
use std::collections::VecDeque;
fn setup() -> (support::Fixture, Workspace) {
    let f = support::Fixture::new();
    f.write("root", "one");
    f.commit();
    for n in ["model", "api", "tests"] {
        f.git(&["switch", "-qc", n]);
        f.write(n, "x");
        f.commit()
    }
    let c = Cancel::default();
    let snap = std::sync::Arc::new(
        Repository::open(&f.root, &c)
            .unwrap()
            .snapshot(0, Default::default(), &c)
            .unwrap(),
    );
    let open = || Workspace::open(snap.clone(), &f.root.with_file_name("stack"), &c).unwrap();
    for edit in std::iter::once(Edit::Create {
        name: "Series".into(),
        base: "refs/heads/main".into(),
    })
    .chain(
        ["model", "api", "tests"]
            .iter()
            .enumerate()
            .map(|(index, name)| Edit::Adopt {
                index,
                branch: format!("refs/heads/{name}"),
            }),
    ) {
        let w = open();
        w.accept(&w.propose(1, edit, &c).unwrap(), &c).unwrap()
    }
    let w = open();
    (f, w)
}
#[test]
fn dependency_order_partial_adoption_and_merge() {
    let (f, w) = setup();
    let c = Cancel::default();
    let before = f.git(&["show-ref"]);
    let plan = |scene| fixture::inspect(&w, 1, scene, &c).unwrap();
    let report = plan(1);
    assert!(report.rows().iter().all(|v| v.health == "Synchronized"));
    assert_eq!(report.rows()[1].state, "Draft");
    let partial = plan(2);
    assert!(partial.rows()[1].action == Some(Step::Publish));
    assert!(partial.rows()[2].action.is_none());
    let create = plan(3);
    assert!(create.rows()[1].action == Some(Step::Create));
    assert!(create.rows()[2].action.is_none());
    assert!(create.review(1, "".into(), "".into(), true).is_err());
    assert!(plan(4).rows()[1].action == Some(Step::Retarget));
    let merged = plan(5);
    assert_eq!(merged.rows()[0].state, "Merged");
    assert!(merged.rows()[1].action.is_none());
    assert!(plan(6).rows()[0].action == Some(Step::Adopt));
    let moved = plan(10);
    assert_eq!(moved.rows()[0].health, "PR head changed");
    assert!(moved.rows()[0].action.is_none());
    let pending = plan(7);
    assert!(pending.rows()[0].action == Some(Step::Reconcile));
    assert!(pending.rows()[1].action.is_none());
    let mut stale = pending.rows()[0].clone();
    stale.remote = None;
    assert!(!matches_result(
        pending.book.pending.as_ref().unwrap(),
        &stale
    ));
    assert!(plan(9).rows().iter().all(|v| v.action == Some(Step::Link)));
    assert_eq!(f.git(&["show-ref"]), before);
    c.cancel();
    assert!(fixture::inspect(&w, 1, 1, &c).is_err());
}
struct Mock(Mutex<VecDeque<Value>>);
impl Http for Mock {
    fn send(&self, q: Request) -> Result<Zeroizing<Vec<u8>>> {
        let Request::Pull(_, call) = q else { panic!() };
        assert!(call.path.starts_with("repos/example/atlas/"));
        if let Some((verb, body)) = call.payload {
            match verb {
                Verb::Patch => assert_eq!(body, json!({"base":"model"})),
                Verb::Post => assert_eq!(
                    body,
                    json!({"head":"api","base":"model","title":"Sample change","body":"Keep this text","draft":true})
                ),
                _ => panic!(),
            }
        }
        let v = self.0.lock().unwrap().pop_front().ok_or(Error::Timeout)?;
        Ok(Zeroizing::new(serde_json::to_vec(&v).unwrap()))
    }
}
fn mock(service: &mut Service, replies: Vec<Value>) {
    service.http = Box::new(Mock(Mutex::new(replies.into())))
}
#[test]
fn retarget_only_changes_base_and_verifies_identity() {
    let (f, w) = setup();
    let c = Cancel::default();
    let report = fixture::inspect(&w, 1, 4, &c).unwrap();
    let v = report
        .review(1, String::new(), String::new(), false)
        .unwrap();
    let r = v.row();
    let old = r.pull.as_ref().unwrap();
    let project = report.scope().project();
    let mut service = Service::new(f.temp.path().join("profile"));
    let new = fixture::pull(1, "api", &r.tip, "model", &r.parent);
    mock(
        &mut service,
        vec![
            fixture::pull(1, "api", &r.tip, "main", &old.base),
            fixture::reference("model", &r.parent),
            new.clone(),
            new,
        ],
    );
    let s = Session {
        service: &service,
        project: &project,
        c: &c,
        token: "fixture",
    };
    let actual = s.write_pull(&v, None).unwrap();
    assert_eq!(actual.target, "model");
    assert_eq!(actual.id, old.id)
}
#[test]
fn create_receipt_survives_lost_response_and_restart() {
    let (f, w) = setup();
    let c = Cancel::default();
    let mut report = fixture::inspect(&w, 1, 3, &c).unwrap();
    report.book.scope.family = hash(b"family");
    let project = report.scope().project();
    let store = Storage::isolated(f.temp.path().to_owned());
    let mut service = Service::new(store.accounts_path());
    let state = State::inspect(w.catalog().snapshot().clone(), &c).unwrap();
    let v = report
        .review(1, "Sample change".into(), "Keep this text".into(), true)
        .unwrap();
    let r = v.row();
    let refs = vec![
        fixture::reference("api", &r.tip)[0].clone(),
        fixture::reference("model", &r.parent)[0].clone(),
        json!({"ahead_by":1}),
    ];
    let empty = Book::empty(report.scope().clone());
    empty.save(&service, &report.book).unwrap();
    mock(&mut service, refs);
    let session = Session {
        service: &service,
        project: &project,
        c: &c,
        token: "fixture",
    };
    assert_eq!(
        session.apply(&store, &state, &v, "https://github.com/example/atlas.git"),
        Err(Error::Pending)
    );
    let reopened = Service::new(store.accounts_path());
    let pending = empty.read(&reopened).unwrap();
    assert!(pending.pending.is_some());
    assert!(report.book.save(&reopened, &report.book).is_err());
    let mut other = empty.clone();
    other.scope.account = 2;
    assert!(other.read(&reopened).unwrap().pending.is_none());
    let mut seen = r.clone();
    seen.pull = Some(
        serde_json::from_value::<Pull>(fixture::pull(1, "api", &r.tip, "model", &r.parent))
            .unwrap()
            .revision(),
    );
    assert!(matches_result(pending.pending.as_ref().unwrap(), &seen));
    pending.finish(&reopened, &seen, seen.pull.clone()).unwrap();
    let done = empty.read(&reopened).unwrap();
    assert!(done.pending.is_none());
    assert_eq!(done.completed.len(), 1);
    let data = fs::read_to_string(done.file(&reopened)).unwrap();
    assert!(!data.contains("Keep this text"));
    fs::write(done.file(&reopened), b"invalid").unwrap();
    assert!(done.read(&reopened).is_err())
}
#[test]
fn creation_and_hostile_provider_results() {
    let (f, w) = setup();
    let c = Cancel::default();
    let report = fixture::inspect(&w, 1, 3, &c).unwrap();
    let project = report.scope().project();
    let mut service = Service::new(f.temp.path().join("profile"));
    let v = report
        .review(1, "Sample change".into(), "Keep this text".into(), true)
        .unwrap();
    let r = v.row();
    let mut result = fixture::pull(1, "api", &r.tip, "model", &r.parent);
    result["body"] = json!(v.body());
    let mut fork = result.clone();
    fork["head"]["repo"]["id"] = json!(33);
    mock(
        &mut service,
        vec![
            result.clone(),
            result.clone(),
            json!([fork]),
            json!([result.clone(), result]),
            fixture::reference("api-more", &r.tip),
        ],
    );
    let s = Session {
        service: &service,
        project: &project,
        c: &c,
        token: "fixture",
    };
    let prepared = NewPull {
        base: r.base.clone(),
        head: r.head.clone(),
        from: r.tip.clone(),
        to: r.parent.clone(),
        title: v.title.clone(),
        description: v.body.clone(),
    };
    assert_eq!(s.write_pull(&v, Some(prepared)).unwrap().number, 102);
    assert!(matches!(s.find_pull("api", None), Err(Error::Mismatch)));
    assert!(matches!(s.find_pull("api", None), Err(Error::Changed)));
    assert!(s.observed_ref("api").unwrap().is_none())
}

#[test]
fn composition_and_identity_survive_reopen() {
    let (f, w) = setup();
    let c = Cancel::default();
    let mut report = fixture::inspect(&w, 1, 3, &c).unwrap();
    let store = Storage::isolated(f.temp.path().to_owned());
    report.book.scope.family = hash(report.common.as_os_str().as_encoded_bytes());
    report.profile = Service::new(store.accounts_path()).path;
    let s = Service::new(store.accounts_path());
    let empty = Book::empty(report.scope().clone());
    empty.save(&s, &report.book).unwrap();
    let lock = store.publication_lock(&report.common).unwrap();
    assert!(matches!(
        report.save_composition(&store, 1, "text".into(), "".into(), true),
        Err(Error::Busy)
    ));
    let independent = store
        .publication_lock(&f.root.with_file_name("another"))
        .unwrap();
    drop(lock);
    let updated = report
        .save_composition(
            &store,
            1,
            "Review changes".into(),
            "Local text".into(),
            true,
        )
        .unwrap();
    let b = empty.read(&Service::new(store.accounts_path())).unwrap();
    drop(independent);
    assert!(b == updated.book);
    let mut stale = updated.clone();
    stale.rows[1].parent = "a".repeat(40);
    assert!(stale.review(1, "Change".into(), "".into(), false).is_err());
    for i in 0..3 {
        let mut x = empty.clone();
        match i {
            0 => x.scope.stack += 1,
            1 => x.scope.repository += 1,
            _ => x.scope.family = hash(b"two"),
        }
        assert!(x.read(&s).unwrap().drafts.is_empty())
    }
    let mut bad = empty;
    bad.scope.remote = "other".into();
    assert!(bad.read(&s).is_err())
}

#[test]
fn lease_requires_a_known_tracking_tip() {
    let (f, _) = setup();
    f.git(&["switch", "-qc", "other", "main"]);
    f.write("other", "peer");
    f.commit();
    f.git(&["update-ref", "refs/remotes/origin/model", "other"]);
    let c = Cancel::default();
    let snap = Repository::open(&f.root, &c)
        .unwrap()
        .snapshot(0, Default::default(), &c)
        .unwrap();
    let w = Workspace::open(snap.into(), &f.root.with_file_name("stack"), &c).unwrap();
    let r = fixture::inspect(&w, 1, 8, &c).unwrap();
    assert!(r.rows()[0].action == Some(Step::Lease));
    assert_ne!(r.rows()[0].remote.as_ref(), Some(&r.rows()[0].tip));
}
