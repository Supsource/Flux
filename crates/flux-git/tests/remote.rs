mod support;
use flux_git::{Cancel, Repository, remote::*};
use std::{fs, path::Path, sync::Arc};
use support::Fixture;

fn state(path: &Path) -> State {
    let c = Cancel::default();
    let repo = Repository::open(path, &c).unwrap();
    State::inspect(
        Arc::new(repo.snapshot(1, Default::default(), &c).unwrap()),
        &c,
    )
    .unwrap()
}
fn run(f: &Fixture, op: Operation) -> Result<Outcome> {
    state(&f.root).execute("team", "main", op, None, &Cancel::default(), |_| {})
}
fn setup() -> Fixture {
    let f = Fixture::new();
    f.write("a", "initial");
    f.commit();
    f.git(&["init", "--bare", "-b", "main", "../server.git"]);
    let url = f
        .root
        .parent()
        .unwrap()
        .join("server.git")
        .to_str()
        .unwrap()
        .into();
    state(&f.root)
        .edit(
            Edit::Add {
                name: "team".into(),
                url,
            },
            &Cancel::default(),
        )
        .unwrap();
    f
}
fn pair() -> Fixture {
    let f = setup();
    assert_eq!(
        run(&f, Operation::Publish { track: true }),
        Ok(Outcome::Published)
    );
    f.git(&["clone", "../server.git", "../peer"]);
    f
}
fn peer(f: &Fixture) {
    f.write("../peer/b", "remote");
    f.git(&["-C", "../peer", "add", "b"]);
    f.git(&["-C", "../peer", "commit", "-m", "other"]);
    f.git(&["-C", "../peer", "push", "origin", "main"]);
}
fn fetch() -> Operation {
    Operation::Fetch {
        prune: false,
        tags: false,
    }
}
fn remote(f: &Fixture) -> Vec<u8> {
    f.git(&["--git-dir=../server.git", "rev-parse", "refs/heads/main"])
}

#[test]
fn configure_and_stale() {
    let f = setup();
    let s = state(&f.root);
    assert_eq!(s.divergence, Divergence::Untracked);
    let rename = || Edit::Rename {
        from: "team".into(),
        to: "work".into(),
    };
    f.git(&["config", "user.name", "Example"]);
    assert!(s.edit(rename(), &Cancel::default()).is_err());
    state(&f.root).edit(rename(), &Cancel::default()).unwrap();
    assert_eq!(f.git(&["remote"]), b"work\n");
    state(&f.root)
        .edit(Edit::Remove("work".into()), &Cancel::default())
        .unwrap();
    assert!(f.git(&["remote"]).is_empty());
    assert_eq!(f.git(&["config", "--local", "user.name"]), b"Example\n");
    assert!(f.root.join("../server.git/HEAD").exists());
}
#[test]
fn publish_fetch_pull_push() {
    let f = pair();
    assert_eq!(remote(&f), f.git(&["rev-parse", "HEAD"]));
    assert_eq!(run(&f, Operation::Push), Ok(Outcome::Current));
    peer(&f);
    let head = f.git(&["rev-parse", "HEAD"]);
    let index = fs::read(f.root.join(".git/index")).unwrap();
    assert!(matches!(
        run(&f, fetch()).unwrap(),
        Outcome::Fetched(Changes { updated: 1, .. })
    ));
    assert_eq!(head, f.git(&["rev-parse", "HEAD"]));
    assert_eq!(index, fs::read(f.root.join(".git/index")).unwrap());
    assert!(!f.root.join("b").exists());
    assert_eq!(
        state(&f.root).divergence,
        Divergence::Counts {
            ahead: 0,
            behind: 1
        }
    );
    assert_eq!(run(&f, Operation::Pull), Ok(Outcome::FastForward));
    assert_eq!(remote(&f), f.git(&["rev-parse", "HEAD"]));
    assert_eq!(fs::read(f.root.join("b")).unwrap(), b"remote");
    assert!(f.git(&["status", "--porcelain"]).is_empty());
    f.write("a", "mine");
    f.commit();
    assert_eq!(run(&f, Operation::Push), Ok(Outcome::Pushed));
    assert_eq!(remote(&f), f.git(&["rev-parse", "HEAD"]));
}
#[test]
fn stale_lease_and_divergence() {
    let f = pair();
    f.write("a", "mine");
    f.commit();
    let reviewed = state(&f.root);
    let expected = reviewed.tracking("team", "main").unwrap().to_owned();
    peer(&f);
    let changed = remote(&f);
    let op = Operation::Lease { expected };
    assert_eq!(
        reviewed.execute("team", "main", op.clone(), None, &Cancel::default(), |_| {}),
        Err(Issue::Rejected)
    );
    assert_eq!(run(&f, Operation::Push), Err(Issue::Rejected));
    assert_eq!(run(&f, Operation::Pull), Err(Issue::Diverged));
    assert_eq!(remote(&f), changed);
    assert!(run(&f, op).is_err());
    let new = state(&f.root);
    assert_eq!(
        new.divergence,
        Divergence::Counts {
            ahead: 1,
            behind: 1
        }
    );
    assert_eq!(
        run(
            &f,
            Operation::Lease {
                expected: new.tracking("team", "main").unwrap().into()
            }
        ),
        Ok(Outcome::Pushed)
    );
    assert_eq!(remote(&f), f.git(&["rev-parse", "HEAD"]));
}
#[test]
fn dirty_hooks_and_wrong_destinations() {
    let f = pair();
    peer(&f);
    f.write("b", "keep");
    assert_eq!(run(&f, Operation::Pull), Err(Issue::Dirty));
    assert_eq!(fs::read(f.root.join("b")).unwrap(), b"keep");
    f.write(".git/hooks/pre-push", "exit 1");
    assert_eq!(run(&f, Operation::Push), Err(Issue::Hooks));
    f.git(&[
        "config",
        "remote.team.url",
        "https://example:synthetic@github.com/org/path",
    ]);
    let s = state(&f.root);
    assert_eq!(s.remotes[0].fetch, ["[blocked URL]"]);
    assert_eq!(run(&f, fetch()), Err(Issue::UnsafeConfig));
}
#[test]
fn cancel_and_rewrite() {
    let f = setup();
    let c = Cancel::default();
    c.cancel();
    assert!(
        state(&f.root)
            .execute("team", "main", fetch(), None, &c, |_| {})
            .is_err()
    );
    f.git(&[
        "config",
        "url.https://invalid.example/.insteadOf",
        "https://github.com/",
    ]);
    assert_eq!(run(&f, fetch()), Err(Issue::UnsafeConfig));
}

#[test]
fn separate_push_and_verify() {
    let f = pair();
    let before = remote(&f);
    f.git(&["init", "--bare", "-b", "main", "../other.git"]);
    let s = state(&f.root);
    let alt = f
        .root
        .parent()
        .unwrap()
        .join("other.git")
        .to_str()
        .unwrap()
        .to_owned();
    s.edit(
        Edit::Urls {
            name: "team".into(),
            url: s.remotes[0].fetch[0].clone(),
            push: Some(alt),
        },
        &Cancel::default(),
    )
    .unwrap();
    f.write("a", "mine");
    f.commit();
    assert_eq!(
        run(&f, Operation::Verify { push: true }),
        Ok(Outcome::Verified(None))
    );
    assert_eq!(run(&f, Operation::Push), Ok(Outcome::Pushed));
    assert_eq!(remote(&f), before);
    assert_eq!(
        run(&f, Operation::Verify { push: true }),
        Ok(Outcome::Verified(state(&f.root).tip))
    );
    assert_eq!(
        run(&f, Operation::Verify { push: false }),
        Ok(Outcome::Verified(Some(
            String::from_utf8(before).unwrap().trim().into()
        )))
    );
    assert_eq!(
        state(&f.root).divergence,
        Divergence::Counts {
            ahead: 1,
            behind: 0
        }
    );
    f.git(&[
        "config",
        "--add",
        "remote.team.pushurl",
        "https://example.invalid/other",
    ]);
    assert_eq!(run(&f, Operation::Push), Err(Issue::UnsafeConfig));
}
#[test]
fn prune_tags_and_custom_mapping() {
    let f = pair();
    f.git(&["update-ref", "refs/remotes/team/obsolete", "HEAD"]);
    f.git(&["update-ref", "refs/remotes/unrelated/old", "HEAD"]);
    f.git(&["--git-dir=../server.git", "tag", "release"]);
    run(&f, fetch()).unwrap();
    assert!(
        f.run(&["show-ref", "--verify", "refs/remotes/team/obsolete"])
            .status
            .success()
    );
    assert!(
        !f.run(&["show-ref", "--verify", "refs/tags/release"])
            .status
            .success()
    );
    assert!(matches!(
        run(
            &f,
            Operation::Fetch {
                tags: true,
                prune: true
            }
        )
        .unwrap(),
        Outcome::Fetched(Changes {
            pruned: 1,
            tags: 1,
            ..
        })
    ));
    assert!(
        f.run(&["show-ref", "--verify", "refs/remotes/unrelated/old"])
            .status
            .success()
    );
    assert!(
        !f.run(&["show-ref", "--verify", "refs/remotes/team/obsolete"])
            .status
            .success()
    );
    f.git(&["config", "remote.team.fetch", "+refs/heads/*:refs/heads/*"]);
    assert_eq!(run(&f, fetch()), Err(Issue::UnsafeConfig));
}
#[test]
fn stale_state_and_publication_outcomes() {
    let f = setup();
    let s = state(&f.root);
    f.write("a", "another");
    f.commit();
    assert!(
        s.execute(
            "team",
            "main",
            Operation::Push,
            None,
            &Cancel::default(),
            |_| {}
        )
        .is_err()
    );
    f.write(".git/config.lock", "other writer");
    assert_eq!(
        run(&f, Operation::Publish { track: true }),
        Err(Issue::Published)
    );
    assert_eq!(remote(&f), f.git(&["rev-parse", "HEAD"]));
    assert!(state(&f.root).upstream.is_none());
    assert_eq!(
        fs::read(f.root.join(".git/config.lock")).unwrap(),
        b"other writer"
    );
    fs::remove_file(f.root.join(".git/config.lock")).unwrap();
    f.write("a", "again");
    f.commit();
    let old = remote(&f);
    assert_eq!(
        run(&f, Operation::Publish { track: true }),
        Err(Issue::Rejected)
    );
    assert_eq!(old, remote(&f));
    state(&f.root)
        .edit(
            Edit::Track {
                remote: "team".into(),
                branch: "main".into(),
            },
            &Cancel::default(),
        )
        .unwrap();
    assert_eq!(state(&f.root).divergence, Divergence::Missing);
}
#[test]
fn staged_ignored_and_conversion() {
    let f = pair();
    peer(&f);
    let head = f.git(&["rev-parse", "HEAD"]);
    f.write(".git/info/exclude", "b\n");
    f.write("b", "ignored");
    assert_eq!(run(&f, Operation::Pull), Err(Issue::Dirty));
    fs::remove_file(f.root.join("b")).unwrap();
    f.write("a", "edited");
    assert_eq!(run(&f, Operation::Pull), Err(Issue::Dirty));
    f.git(&["add", "a"]);
    let index = fs::read(f.root.join(".git/index")).unwrap();
    assert_eq!(run(&f, Operation::Pull), Err(Issue::Dirty));
    run(&f, fetch()).unwrap();
    assert_eq!(index, fs::read(f.root.join(".git/index")).unwrap());
    assert_eq!(head, f.git(&["rev-parse", "HEAD"]));
    f.git(&["config", "filter.test.clean", "false"]);
    assert_eq!(run(&f, Operation::Pull), Err(Issue::Hooks));
}
#[test]
fn publication_cancellation_and_lease_release() {
    let f = pair();
    f.write("a", "changed");
    f.commit();
    let c = Cancel::default();
    let s = state(&f.root);
    let mut conflict = false;
    let result = s.execute("team", "main", Operation::Push, None, &c, |stage| {
        if stage == Stage::Sending {
            c.cancel();
            conflict = matches!(
                run(&f, fetch()),
                Err(Issue::Local(flux_git::mutation::Failure::Busy))
            );
        }
    });
    assert!(conflict);
    assert_eq!(result, Err(Issue::Uncertain));
    assert!(matches!(
        run(&f, Operation::Verify { push: true }),
        Ok(Outcome::Verified(Some(_)))
    ));
}
#[test]
fn detached_and_unborn() {
    let f = Fixture::new();
    assert_eq!(state(&f.root).divergence, Divergence::Unborn);
    f.write("a", "test");
    f.commit();
    f.git(&["checkout", "--detach"]);
    assert_eq!(state(&f.root).divergence, Divergence::Detached);
}

#[test]
fn protected_remote_and_unrelated_refs() {
    let f = pair();
    let old = remote(&f);
    f.git(&["--git-dir=../server.git", "branch", "spare", "main"]);
    f.git(&[
        "--git-dir=../server.git",
        "config",
        "receive.denyNonFastForwards",
        "true",
    ]);
    peer(&f);
    run(&f, fetch()).unwrap();
    f.write("a", "mine");
    f.commit();
    let current = remote(&f);
    let expected = String::from_utf8(current.clone())
        .unwrap()
        .trim()
        .to_owned();
    assert_eq!(run(&f, Operation::Lease { expected }), Err(Issue::Rejected));
    assert_eq!(remote(&f), current);
    assert_eq!(
        f.git(&["--git-dir=../server.git", "rev-parse", "spare"]),
        old
    );
}
#[test]
fn fetch_succeeds_before_checkout_veto() {
    let f = pair();
    f.write("../peer/.gitattributes", "*.bin filter=external\n");
    f.git(&["-C", "../peer", "add", ".gitattributes"]);
    f.git(&["-C", "../peer", "commit", "-m", "configuration"]);
    f.git(&["-C", "../peer", "push", "origin", "main"]);
    let local = f.git(&["rev-parse", "HEAD"]);
    assert_eq!(run(&f, Operation::Pull), Err(Issue::AfterFetch));
    assert_eq!(f.git(&["rev-parse", "HEAD"]), local);
    assert_eq!(f.git(&["rev-parse", "team/main"]), remote(&f));
    assert!(!f.root.join(".gitattributes").exists());
}
#[test]
fn incomplete_history_and_stale_head() {
    let f = pair();
    let s = state(&f.root);
    f.write("a", "later");
    f.commit();
    assert!(
        s.execute(
            "team",
            "main",
            Operation::Push,
            None,
            &Cancel::default(),
            |_| {}
        )
        .is_err()
    );
    let current = f.git(&["rev-parse", "HEAD"]);
    f.write(".git/shallow", &current);
    assert_eq!(state(&f.root).divergence, Divergence::Unknown);
    assert_eq!(run(&f, fetch()), Err(Issue::History));
    assert_ne!(remote(&f), current)
}
#[test]
fn malicious_refspec_mirror_and_conflicting_lock() {
    let f = pair();
    peer(&f);
    let before = f.git(&["rev-parse", "team/main"]);
    f.git(&["config", "remote.team.mirror", "true"]);
    assert_eq!(run(&f, Operation::Push), Err(Issue::UnsafeConfig));
    f.git(&["config", "--unset", "remote.team.mirror"]);
    f.write(".git/refs/remotes/team/main.lock", "other");
    assert_eq!(run(&f, fetch()), Err(Issue::RefConflict));
    assert_eq!(f.git(&["rev-parse", "team/main"]), before);
    assert_eq!(
        fs::read(f.root.join(".git/refs/remotes/team/main.lock")).unwrap(),
        b"other"
    );
}

#[test]
fn account_destination_checks_before_lookup() {
    let f = setup();
    let c = Cancel::default();
    let github = "https://github.com/demo/project.git";
    f.git(&["config", "remote.team.url", github]);
    f.git(&[
        "config",
        "remote.team.pushurl",
        "https://github.com.invalid/demo/project.git",
    ]);
    let review = state(&f.root);
    assert_eq!(
        review.credential_destination("team", &fetch(), &c),
        Ok(github)
    );
    assert_eq!(
        review.credential_destination("team", &Operation::Push, &c),
        Err(Issue::Destination)
    );
    f.git(&[
        "config",
        "remote.team.pushurl",
        "https://github.com/demo/other.git",
    ]);
    assert!(review.credential_destination("team", &fetch(), &c).is_err());
    let review = state(&f.root);
    assert_eq!(
        review.credential_destination("team", &Operation::Push, &c),
        Ok("https://github.com/demo/other.git")
    );
    f.git(&[
        "config",
        "url.https://other.invalid/.pushInsteadOf",
        "https://github.com/",
    ]);
    assert!(
        state(&f.root)
            .credential_destination("team", &Operation::Push, &c)
            .is_err()
    );
}

#[test]
fn divergence_matches_git_after_merge() {
    let f = pair();
    f.git(&["checkout", "-b", "side"]);
    f.write("side", "side");
    f.commit();
    f.git(&["checkout", "main"]);
    f.write("main", "main");
    f.commit();
    f.git(&["merge", "--no-edit", "side"]);
    let old = state(&f.root);
    assert_eq!(
        old.divergence,
        Divergence::Counts {
            ahead: 3,
            behind: 0
        }
    );
    assert_eq!(
        f.git(&["rev-list", "--left-right", "--count", "HEAD...team/main"]),
        b"3\t0\n"
    );
    peer(&f);
    run(&f, fetch()).unwrap();
    let c = Cancel::default();
    let s = Repository::open(&f.root, &c)
        .unwrap()
        .snapshot(1, Default::default(), &c)
        .unwrap();
    assert_eq!(
        State::inspect_cached(Arc::new(s), &c, Some(&old))
            .unwrap()
            .divergence,
        Divergence::Counts {
            ahead: 3,
            behind: 1
        }
    );
}

#[test]
fn stack_member_exact_publication_and_private_refs() {
    let f = pair();
    let id = |name: &str| {
        String::from_utf8(f.git(&["rev-parse", name]))
            .unwrap()
            .trim()
            .to_owned()
    };
    let root = id("main");
    f.git(&["update-ref", "refs/flux/stacks/1/0", &root]);
    f.git(&["switch", "-qc", "topic"]);
    f.write("b", "initial");
    f.commit();
    let first = id("topic");
    f.git(&["switch", "main"]);
    f.write("a", "dirty");
    let push = |tip: &str, old: Option<&str>, rewrite| {
        state(&f.root).execute(
            "team",
            "topic",
            Operation::Member {
                tip: tip.into(),
                expected: old.map(String::from),
                rewrite,
            },
            None,
            &Cancel::default(),
            |_| {},
        )
    };
    assert!(push(&root, None, false).is_err());
    push(&first, None, false).unwrap();
    assert_eq!(fs::read(f.root.join("a")).unwrap(), b"dirty");
    assert!(
        f.git(&["--git-dir=../server.git", "for-each-ref", "refs/flux"])
            .is_empty()
    );
    f.git(&["switch", "topic"]);
    f.write("b", "next");
    f.commit();
    let second = id("topic");
    assert!(push(&second, None, false).is_err());
    push(&second, Some(&first), false).unwrap();
    f.write("b", "rewrite");
    f.git(&["commit", "--amend", "-qam", "rewrite"]);
    let new = id("topic");
    assert!(push(&new, Some(&second), false).is_err());
    f.git(&[
        "--git-dir=../server.git",
        "update-ref",
        "refs/heads/topic",
        &root,
    ]);
    assert!(push(&new, Some(&second), true).is_err());
    f.git(&[
        "--git-dir=../server.git",
        "update-ref",
        "refs/heads/topic",
        &second,
    ]);
    push(&new, Some(&second), true).unwrap();
    assert_eq!(
        f.git(&["--git-dir=../server.git", "rev-parse", "topic"]),
        f.git(&["rev-parse", "topic"])
    );
    f.git(&["config", "remote.team.mirror", "true"]);
    assert!(push(&new, None, false).is_err());
}
