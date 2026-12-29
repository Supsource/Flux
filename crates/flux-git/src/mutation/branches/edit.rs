use super::*;
use std::process::Stdio;
pub enum Edit {
    Create {
        name: String,
        track: bool,
        switch: bool,
    },
    Switch,
    Detach,
    Rename(String),
    Delete,
}
impl Catalog {
    pub fn apply(&self, source: &str, edit: Edit, c: &Cancel) -> Result<()> {
        let _lease = Lease::take(&self.snap.location)?;
        let b = Backend::new(&self.snap, c)?;
        self.fresh(&b)?;
        let tip = self.resolve(&b, source)?;
        let entry = self.get(source);
        let local = || entry.filter(|e| e.local()).ok_or(Issue::Missing);
        let check_name = |n: &str| -> Result<()> {
            self.valid_name(n)?;
            b.run(&["check-ref-format", "--branch", n], &[])
                .map_err(|_| Issue::Name)?;
            if b.config()?.keys().any(|k| {
                k.rsplit_once('.')
                    .is_some_and(|(prefix, _)| prefix == format!("branch.{}", n.to_lowercase()))
            }) {
                return Err(Issue::Collision);
            }
            Ok(())
        };
        match edit {
            Edit::Create {
                name,
                track,
                switch,
            } => {
                check_name(&name)?;
                if track && !entry.is_some_and(Entry::remote) {
                    return Err(Issue::Missing);
                }
                let dest = format!("refs/heads/{name}");
                if occupied(&b)?.contains(&dest) {
                    return Err(Issue::Occupied);
                }
                self.transaction(&b, &format!("create {dest} {tip}"), &dest)?;
                if track {
                    run(
                        &b,
                        &[
                            "branch",
                            &format!("--set-upstream-to={source}"),
                            "--",
                            &name,
                        ],
                    )
                    .map_err(|_| Issue::Partial)?;
                }
                if switch {
                    let repo = validate(&self.snap, c).map_err(|_| Issue::Partial)?;
                    let snap = repo
                        .snapshot(0, Default::default(), c)
                        .map_err(|_| Issue::Partial)?;
                    if snap.metadata.head != self.snap.metadata.head
                        || snap.index_stamp != self.snap.index_stamp
                    {
                        return Err(Issue::Partial);
                    }
                    let next = Self::inspect(snap.into(), c).map_err(|_| Issue::Partial)?;
                    if next.get(&dest).is_none_or(|v| v.tip != tip) {
                        return Err(Issue::Partial);
                    }
                    next.checkout(&b, Some(&name), &tip)
                        .map_err(|_| Issue::Partial)?
                }
            }
            Edit::Switch => {
                let e = local()?;
                if e.current {
                    return Ok(());
                }
                self.checkout(&b, Some(e.name()), &tip)?
            }
            Edit::Detach => self.checkout(&b, None, &tip)?,
            Edit::Rename(new) => {
                let e = local()?;
                if e.occupied {
                    return Err(Issue::Occupied);
                }
                check_name(&new)?;
                self.fresh(&b)?;
                if !e.current && occupied(&b)?.contains(source) {
                    return Err(Issue::Occupied);
                }
                run(&b, &["branch", "-m", "--", e.name(), &new])?;
                let after = b
                    .run(
                        &["rev-parse", "--verify", &format!("refs/heads/{new}")],
                        &[],
                    )
                    .map_err(|_| Issue::Uncertain)?;
                if text(&after)?.trim() != tip {
                    return Err(Issue::Uncertain);
                }
            }
            Edit::Delete => {
                let e = local()?;
                if e.current || e.occupied {
                    return Err(Issue::Occupied);
                }
                let head = self.head().filter(|e| e.local()).ok_or(Issue::Missing)?;
                if !matches!(
                    remote::counts(&b, &head.tip, &tip)?,
                    remote::Divergence::Counts { behind: 0, .. }
                ) {
                    return Err(Issue::Unmerged);
                }
                self.transaction(
                    &b,
                    &format!(
                        "verify {} {}\ndelete {source} {tip}",
                        head.reference, head.tip
                    ),
                    source,
                )?;
            }
        }
        Ok(())
    }
    pub(super) fn transaction(&self, b: &Backend, operation: &str, reference: &str) -> Result<()> {
        let mut cmd = b.cmd(&[
            "update-ref",
            "--no-deref",
            "--stdin",
            "-m",
            "Flux reference",
        ]);
        cmd.stdin(Stdio::piped());
        let mut child = Running::start(&mut cmd, Policy::Reference, &b.cancel)?;
        child
            .prepare(format!("start\n{operation}\nprepare\n").as_bytes())
            .map_err(|_| Failure::RefLock)?;
        self.fresh(b)?;
        if occupied(b)?.contains(reference) {
            return Err(Issue::Occupied);
        }
        b.cancel.check()?;
        child.publish().map_err(|_| Issue::Uncertain)
    }
    pub(super) fn checkout(&self, b: &Backend, name: Option<&str>, tip: &str) -> Result<()> {
        let old = self.head().ok_or(Issue::Missing)?;
        remote::pull::clean(&self.snap, b)?;
        remote::pull::trees(b, &[&old.tip, tip])?;
        self.fresh(b)?;
        let flags = [
            "switch",
            "--no-guess",
            "--no-recurse-submodules",
            "--no-overwrite-ignore",
        ];
        let mut args = flags.to_vec();
        if let Some(n) = name {
            let r = format!("refs/heads/{n}");
            if occupied(b)?.contains(&r) {
                return Err(Issue::Occupied);
            }
            if self.resolve(b, &r)? != tip {
                return Err(Failure::Stale.into());
            }
            args.extend(["--", n])
        } else {
            args.extend(["--detach", tip])
        }
        run(b, &args)?;
        verify(b, name, tip)
    }
}
pub(super) fn verify(b: &Backend, name: Option<&str>, tip: &str) -> Result<()> {
    let c = Cancel::default();
    let s = crate::Repository::open(&b.loc.root, &c)
        .and_then(|r| r.snapshot(0, Default::default(), &c))
        .map_err(|_| Issue::Uncertain)?;
    if s.metadata.head.commit().is_none_or(|v| v.id.0 != tip)
        || s.metadata.head.branch().map(|v| v.0.as_slice()) != name.map(str::as_bytes)
        || s.status.is_none_or(|v| !v.summary.clean())
    {
        return Err(Issue::Uncertain);
    }
    Ok(())
}
fn run(b: &Backend, args: &[&str]) -> Result<()> {
    b.cancel.check()?;
    let mut cmd = b.cmd(args);
    cmd.env_remove("GIT_INDEX_FILE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
    process::run(&mut cmd, Policy::Commit, &Cancel::default()).map_err(|_| Issue::Uncertain)?;
    Ok(())
}
