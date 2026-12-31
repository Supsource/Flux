//! Offline adapter for the real discovery path. No network, account or mutation capability.
use super::*;
use std::collections::VecDeque;

struct Replies(Mutex<VecDeque<Value>>);
impl Http for Replies {
    fn send(&self, r: Request) -> Result<Zeroizing<Vec<u8>>> {
        let Request::Pull(_, call) = r else {
            return Err(Error::Invalid);
        };
        if call.payload.is_some() {
            return Err(Error::Denied);
        }
        let value = self
            .0
            .lock()
            .map_err(metadata)?
            .pop_front()
            .ok_or(Error::Response)?;
        Ok(Zeroizing::new(
            serde_json::to_vec(&value).map_err(metadata)?,
        ))
    }
}
pub(super) fn reference(name: &str, sha: &str) -> Value {
    json!([{"ref":format!("refs/heads/{name}"),"object":{"type":"commit","sha":sha}}])
}
pub(super) fn pull(i: usize, head: &str, tip: &str, base: &str, parent: &str) -> Value {
    let side = |name: &str, id: &str| json!({"ref":name,"sha":id,"repo":{"id":22,"full_name":"example/atlas"}});
    json!({"number":101+i,"id":901+i,"state":"open","title":"Sample change","draft":i==1,"base":side(base,parent),"head":side(head,tip)})
}
/// Simulate the provider, retaining the selected disposable checkout's real topology.
pub fn inspect(w: &Workspace, id: u64, scene: u8, c: &Cancel) -> Result<Report> {
    let state =
        State::inspect(w.catalog().snapshot().clone(), c).map_err(|_| Error::Destination)?;
    let scope = Scope {
        account: 1,
        repository: 22,
        name: "example/atlas".into(),
        remote: "origin".into(),
        stack: id,
        family: "fixture".into(),
    };
    let project = scope.project();
    let mut book = Book::empty(scope);
    let stack = w
        .stacks()
        .iter()
        .find(|s| s.id == id)
        .ok_or(Error::Missing)?;
    let tip = |name: &str| {
        w.catalog()
            .get(name)
            .map(|e| e.tip.as_str())
            .ok_or(Error::Missing)
    };
    let root = local(&stack.base)?;
    let mut replies = VecDeque::from([reference(root, tip(&stack.base)?)]);
    for (i, node) in stack.nodes.iter().enumerate() {
        let head = local(&node.reference)?;
        let base_ref = stack.parent(i).ok_or(Error::Missing)?;
        let base = local(base_ref)?;
        let sha = tip(&node.reference)?;
        let parent = tip(base_ref)?;
        let unpublished = scene == 2 && i > 0;
        let remote = if scene == 8 && i == 0 {
            state.tracking("origin", head).unwrap_or(sha)
        } else {
            sha
        };
        replies.push_back(if unpublished {
            json!([])
        } else {
            reference(head, remote)
        });
        let mut p = if scene == 4 && i == 1 {
            pull(i, head, sha, root, tip(&stack.base)?)
        } else {
            pull(i, head, remote, base, parent)
        };
        if scene == 5 && i == 0 {
            p["state"] = json!("closed");
            p["merged_at"] = json!("2026-01-01T00:00:00Z")
        }
        // The branch moved between the ref lookup and PR discovery.
        if scene == 10 && i == 0 {
            p["head"]["sha"] = json!(parent);
        }
        let absent = unpublished || scene == 3 && i > 0;
        let known = !(absent || matches!(scene, 6 | 7 | 9 | 10) && i == 0 || scene == 9);
        let revision = if known {
            Some(
                serde_json::from_value::<Pull>(p.clone())
                    .map_err(metadata)?
                    .revision(),
            )
        } else {
            None
        };
        replies.push_back(if known {
            p
        } else if absent {
            json!([])
        } else {
            json!([p])
        });
        if scene != 9 {
            book.links.insert(
                node.id,
                Link {
                    head: head.into(),
                    base: base.into(),
                    verified: (!unpublished).then(|| remote.into()),
                    pull: revision,
                },
            );
        }
        if scene == 7 && i == 0 {
            book.pending = Some(IntentRecord {
                step: Step::Create,
                node: node.id,
                head: head.into(),
                base: base.into(),
                tip: sha.into(),
                parent: parent.into(),
                old: Some(sha.into()),
                prior: None,
                draft: false,
                started: 1,
            })
        }
    }
    let mut service = Service::new(PathBuf::from("offline"));
    service.http = Box::new(Replies(Mutex::new(replies)));
    let session = Session {
        service: &service,
        token: "",
        project: &project,
        c,
    };
    let repo = Repo {
        permissions: Some(crate::hosting::Permissions {
            push: true,
            pull: true,
            admin: false,
        }),
        ..Default::default()
    };
    session.observe(w, &state, book, &repo)
}
