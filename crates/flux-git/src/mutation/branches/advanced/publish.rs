use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Outcome {
    pub tip: String,
    pub protected: String,
    pub late_cancel: bool,
}
pub(super) fn make_commit(
    x: &Sandbox,
    p: &Preview,
    step: &Step,
    parents: &[&str],
) -> Result<String> {
    commit_at(x, &p.identity, p.time, step, parents)
}
pub(super) fn commit_at(
    x: &Sandbox,
    info: &CommitInfo,
    time: u64,
    step: &Step,
    parents: &[&str],
) -> Result<String> {
    let mut args = vec!["commit-tree", &step.tree];
    for id in parents {
        args.extend(["-p", id]);
    }
    let mut cmd = x.cmd(&args)?;

    let author = &info.author;
    let date = format!("@{time} +0000");
    let (name, email, when) = if step.author.is_empty() {
        (author.name.as_str(), author.email.as_str(), date.as_str())
    } else {
        let (name, rest) = step.author.rsplit_once(" <").ok_or(Failure::Identity)?;
        let (email, when) = rest.split_once("> ").ok_or(Failure::Identity)?;
        if !(super::super::super::Person {
            name: name.into(),
            email: email.into(),
        })
        .valid()
            || !when
                .bytes()
                .all(|b| b.is_ascii_digit() || b" +-".contains(&b))
        {
            return Err(Failure::Identity.into());
        }
        (name, email, when)
    };
    let mut input = tempfile::tempfile()?;
    input.write_all(step.message.as_bytes())?;
    if !step.message.ends_with('\n') {
        writeln!(input)?
    }
    input.rewind()?;
    cmd.env("GIT_AUTHOR_NAME", name)
        .env("GIT_AUTHOR_EMAIL", email)
        .env("GIT_AUTHOR_DATE", when)
        .env("GIT_COMMITTER_NAME", &info.committer.name)
        .env("GIT_COMMITTER_EMAIL", &info.committer.email)
        .env("GIT_COMMITTER_DATE", &date)
        .stdin(input);
    let out = process::run(&mut cmd, Policy::Commit, &x.b.cancel)?;
    let id = text(&out)?.trim();
    if !oid(id) {
        return Err(Issue::History);
    }
    let mut header = format!("tree {}\n", step.tree);
    for parent in parents {
        header.push_str(&format!("parent {parent}\n"))
    }
    header.push_str("author ");
    if !x
        .run(&["cat-file", "commit", id], &[])?
        .starts_with(header.as_bytes())
    {
        return Err(Issue::History);
    }
    Ok(id.into())
}
fn materialize(x: &Sandbox, p: &Preview) -> Result<String> {
    match &p.request {
        Request::Rebase(_) => p
            .mapping()
            .iter()
            .rev()
            .find_map(|(_, id)| id.clone())
            .ok_or(Issue::History),
        Request::Pick(_) | Request::Revert(_) => {
            let mut parent = p.old.clone();
            for step in &p.steps {
                parent = make_commit(x, p, step, &[&parent])?
            }
            Ok(parent)
        }
        Request::Save { .. } => {
            let (work, rest) = p.steps.split_last().ok_or(Issue::History)?;
            let mut parents = vec![p.old.clone()];
            for (n, step) in rest.iter().enumerate() {
                let base = [p.old.as_str()];
                parents.push(make_commit(x, p, step, if n == 0 { &base } else { &[] })?)
            }
            make_commit(
                x,
                p,
                work,
                &parents.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        }
        Request::Soft(id) | Request::Mixed(id) => Ok(id.clone()),
        _ => Ok(p.old.clone()),
    }
}
// Any failure between preparation and publication must release Git's locks.
pub(super) struct Prepared(Option<Running>);
impl Prepared {
    pub(super) fn finish(mut self, publish: bool) -> crate::Result<()> {
        let child = self.0.take().ok_or(crate::Error::Internal)?;
        if publish {
            child.publish()
        } else {
            child.abort()
        }
    }
}
impl Drop for Prepared {
    fn drop(&mut self) {
        if let Some(child) = self.0.take() {
            let _ = child.abort();
        }
    }
}
pub(super) fn prepare_ref(
    b: &Backend,
    operation: &str,
    label: &str,
    deref: bool,
) -> Result<Prepared> {
    let mut cmd = b.cmd(&["update-ref", "--create-reflog", "--stdin", "-m", label]);
    if !deref {
        cmd.arg("--no-deref");
    }
    cmd.stdin(Stdio::piped());
    let mut child = Running::start(&mut cmd, Policy::Reference, &b.cancel)?;
    child
        .prepare(format!("start\n{operation}\nprepare\n").as_bytes())
        .map_err(|_| Failure::RefLock)?;
    Ok(Prepared(Some(child)))
}
fn check_head(b: &Backend, p: &Preview) -> Result<()> {
    if fs::read(b.loc.git_dir.join("HEAD"))?.trim_ascii() != format!("ref: {}", p.branch).as_bytes()
    {
        return Err(Failure::Stale.into());
    }
    Ok(())
}
impl Catalog {
    fn drop_one(&self, b: &Backend, id: &str) -> Result<()> {
        let child = prepare_ref(b, &format!("delete refs/stash {id}"), "Flux drop", false)?;
        let current = self.movements("refs/stash", &b.cancel)?;
        if current.truncated || current.rows.len() != 1 || current.rows[0].id != id {
            return Err(Failure::Stale.into());
        }
        child.finish(true).map_err(|_| Issue::Uncertain)?;
        if !b.run(&["for-each-ref", "refs/stash"], &[])?.is_empty() {
            return Err(Issue::Uncertain);
        }
        Ok(())
    }
    pub fn execute(&self, p: &Preview, c: &Cancel) -> Result<Outcome> {
        if p.pause().is_some() {
            return Err(Issue::Conflict);
        }
        let _lease = Lease::take(&self.snap.location)?;
        let b = Backend::new(&self.snap, c)?;
        let x = Sandbox::new(&b, false)?;
        if self.calculate(&x, p.request.clone(), p.time)? != *p {
            return Err(Failure::Stale.into());
        }
        if self.records(c)?.len() >= 32 {
            return Err(Failure::Recovery.into());
        }
        let new = materialize(&x, p)?;
        if matches!(p.request, Request::Rebase(_)) && new == p.old {
            return Err(Failure::Empty.into());
        }
        remote::pull::trees(&b, &[&p.before, &p.after, &p.index])?;
        self.fresh(&b)?;
        let mut lock = Lock::acquire(b.loc)?;
        validate(&self.snap, c)?;
        check_head(&b, p)?;
        let saved = match &p.request {
            Request::Save { .. } => &new,
            Request::Apply { id, .. } | Request::Drop(id) => id,
            _ => &p.old,
        };
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::Recovery)?
            .as_nanos();
        let base = format!("{}{time}-{}", namespace(&b), p.request.label());
        let pending = format!("{base}-pending-{new}");
        // Publish a durable anchor before beginning any checkout or ref movement.
        c.check()?;
        let critical = Backend::new(&self.snap, &Cancel::default())?;
        critical
            .run(
                &["update-ref", "--no-deref", &pending, saved, &"0".repeat(40)],
                &[],
            )
            .map_err(|_| Issue::Uncertain)?;
        let result = self.publish_advanced(&critical, p, &new, &mut lock);
        let state = match result {
            Ok(()) => "complete",
            Err(Issue::PopIncomplete) => "partial",
            Err(_) => "uncertain",
        };
        let done = format!("{base}-{state}-{new}");
        critical
            .run(
                &["update-ref", "--no-deref", "--stdin"],
                format!("create {done} {saved}\ndelete {pending} {saved}\n").as_bytes(),
            )
            .map_err(|_| Issue::Uncertain)?;
        result.map_err(|e| {
            if e == Issue::PopIncomplete {
                e
            } else {
                Issue::Uncertain
            }
        })?;
        Ok(Outcome {
            tip: if matches!(p.request, Request::Save { .. }) {
                p.old.clone()
            } else {
                new
            },
            protected: done,
            late_cancel: c.check().is_err(),
        })
    }
    fn publish_advanced(&self, b: &Backend, p: &Preview, new: &str, lock: &mut Lock) -> Result<()> {
        let x = Sandbox::new(b, false)?;
        let req = &p.request;
        let moving = matches!(
            req,
            Request::Rebase(_)
                | Request::Pick(_)
                | Request::Revert(_)
                | Request::Soft(_)
                | Request::Mixed(_)
        );
        let op = if moving {
            format!("update HEAD {new} {}", p.old)
        } else {
            format!("verify HEAD {}", p.old)
        };
        let head = prepare_ref(b, &op, &format!("Flux {}", req.label()), true)?;
        check_head(b, p)?;
        validate(&self.snap, &b.cancel)?;
        if !lock.matches() {
            return Err(Failure::IndexLock.into());
        }
        if let Request::Drop(id) = req {
            self.drop_one(b, id)?;
            return head.finish(false).map_err(|_| Issue::Uncertain);
        }
        if let Request::Save { .. } = req {
            let old = p.stash_tip.clone().unwrap_or_else(|| "0".repeat(40));
            let label = "Flux stash";
            let child = prepare_ref(b, &format!("update refs/stash {new} {old}"), label, false)?;
            child.finish(true).map_err(|_| Issue::Uncertain)?;
            if self
                .movements("refs/stash", &b.cancel)?
                .rows
                .first()
                .is_none_or(|e| e.id != new)
            {
                return Err(Issue::Uncertain);
            }
        }
        let checkout = !matches!(req, Request::Soft(_) | Request::Mixed(_));
        if checkout {
            // A rebuilt private index forces Git to validate the actual preimage on disk.
            if b.index.exists() {
                fs::remove_file(&b.index)?
            }
            x.run(&["read-tree", &p.before], &[])?;
            x.run(&["update-index", "--really-refresh"], &[])?;
            x.run(
                &[
                    "read-tree",
                    "-m",
                    "-u",
                    "--no-recurse-submodules",
                    &p.before,
                    &p.after,
                ],
                &[],
            )?;
            if x.tree()? != p.after
                || !x
                    .run(
                        &[
                            "diff-files",
                            "--no-ext-diff",
                            "--no-textconv",
                            "--name-only",
                            "-z",
                        ],
                        &[],
                    )?
                    .is_empty()
            {
                return Err(Issue::Uncertain);
            }
        }
        if !matches!(req, Request::Soft(_)) {
            x.run(&["read-tree", &p.index], &[])?;
            if x.tree()? != p.index {
                return Err(Issue::Uncertain);
            }
            lock.publish(&self.snap, &b.cancel, &fs::read(&b.index)?, || {
                check_head(b, p).map_err(|_| Failure::Stale)
            })?;
        }
        check_head(b, p)?;
        head.finish(moving).map_err(|_| Issue::Uncertain)?;
        check_head(b, p)?;
        let current = crate::Repository::open(&b.loc.root, &b.cancel)?.snapshot(
            0,
            Default::default(),
            &b.cancel,
        )?;
        if current
            .metadata
            .head
            .commit()
            .is_none_or(|v| v.id.0 != if moving { new } else { &p.old })
            || current.metadata.head.branch() != self.snap.metadata.head.branch()
        {
            return Err(Issue::Uncertain);
        }
        let observed = Backend::new(&current, &b.cancel)?;
        if Sandbox::new(&observed, false)?.tree()? != p.index {
            return Err(Issue::Uncertain);
        }
        if let Request::Apply { id, pop: true, .. } = req {
            self.drop_one(b, id).map_err(|_| Issue::PopIncomplete)?;
        }
        Ok(())
    }
}
