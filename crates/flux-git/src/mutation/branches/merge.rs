use super::super::CommitInfo;
use super::*;
use std::{
    fs,
    io::{Seek, Write},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    Current,
    FastForward,
    ThreeWay,
    Conflicts,
}
#[derive(PartialEq, Eq)]
pub struct Plan {
    source: String,
    target: String,
    relationship: Relationship,
    strategy: Strategy,
    tree: String,
    paths: Vec<String>,
    identity: Option<CommitInfo>,
}
impl Plan {
    pub(crate) fn source_name(&self) -> &str {
        &self.source
    }
    pub fn strategy(&self) -> Strategy {
        self.strategy
    }
    pub fn relationship(&self) -> &Relationship {
        &self.relationship
    }
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
    pub fn identity(&self) -> Option<&CommitInfo> {
        self.identity.as_ref()
    }
    pub fn tree(&self) -> &str {
        &self.tree
    }
}
fn isolated(b: &Backend, args: &[&str]) -> std::process::Command {
    let mut cmd = b.cmd(args);
    cmd.env("GIT_CONFIG_NOSYSTEM", "1").env(
        "GIT_CONFIG_GLOBAL",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
    );
    cmd
}
fn plan_tree(
    b: &Backend,
    r: &Relationship,
    preview: bool,
) -> Result<(Strategy, String, Vec<String>)> {
    let dir = tempfile::tempdir()?;
    let alt = std::env::join_paths([b.loc.common_dir.join("objects")])
        .map_err(|_| Failure::Unsupported)?;
    let command = |args: &[&str]| {
        let mut cmd = isolated(b, args);
        if preview {
            cmd.env("GIT_OBJECT_DIRECTORY", dir.path())
                .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &alt);
        }
        cmd
    };
    let (strategy, tree) = if r.only_left == 0 {
        (
            Strategy::FastForward,
            text(&b.run(&["rev-parse", &format!("{}^{{tree}}", r.right)], &[])?)?
                .trim()
                .to_owned(),
        )
    } else {
        let mut cmd = command(&[
            "merge-tree",
            "--write-tree",
            "--name-only",
            "-z",
            "--no-messages",
            &r.left,
            &r.right,
        ]);
        let (status, out) = Running::start(&mut cmd, Policy::Index, &b.cancel)?.transfer(|| {});
        let mut fields = out.split(|v| *v == 0);
        let tree = text(fields.next().ok_or(Issue::History)?)?;
        if matches!(status, Err(crate::Error::Command(Some(1)))) && oid(tree) {
            let files = fields
                .take_while(|v| !v.is_empty())
                .map(|v| String::from_utf8_lossy(v).into_owned())
                .collect();
            return Ok((Strategy::Conflicts, String::new(), files));
        }
        status?;
        (Strategy::ThreeWay, tree.into())
    };
    if !oid(&tree) {
        return Err(Issue::History);
    }
    let paths = process::run(
        &mut command(&[
            "diff-tree",
            "-r",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--no-commit-id",
            "--name-only",
            "-z",
            &r.left,
            &tree,
            "--",
        ]),
        Policy::Index,
        &b.cancel,
    )?;
    Ok((
        strategy,
        tree,
        paths
            .split(|v| *v == 0)
            .filter(|v| !v.is_empty())
            .map(|v| String::from_utf8_lossy(v).into_owned())
            .collect(),
    ))
}
impl Catalog {
    pub fn preview(&self, source: &str, c: &Cancel) -> Result<Plan> {
        let b = Backend::new(&self.snap, c)?;
        self.fresh(&b)?;
        let head = self.head().filter(|v| v.local()).ok_or(Issue::Missing)?;
        let r = compare::relationship(&b, head.tip.clone(), self.resolve(&b, source)?)?;
        if r.bases.len() != 1 {
            return Err(Issue::History);
        }
        let mut p = Plan {
            source: source.into(),
            target: head.reference.clone(),
            relationship: r,
            strategy: Strategy::Current,
            tree: String::new(),
            paths: vec![],
            identity: None,
        };
        let r = &p.relationship;
        if r.only_right == 0 {
            return Ok(p);
        }
        remote::pull::clean(&self.snap, &b)?;
        remote::pull::trees(&b, &[&r.left, &r.right, &r.bases[0]])?;
        if b.loc
            .common_dir
            .join("objects/info/alternates")
            .try_exists()?
            || b.loc.common_dir.join("objects").is_symlink()
        {
            return Err(Failure::Unsupported.into());
        }
        (p.strategy, p.tree, p.paths) = plan_tree(&b, r, true)?;
        if p.strategy == Strategy::ThreeWay {
            let info = CommitInfo::read(&self.snap, c)?;
            if let Some(e) = info.policy {
                return Err(e.into());
            }
            if !info.author.valid() || !info.committer.valid() {
                return Err(Failure::Identity.into());
            }
            p.identity = Some(info);
        }
        self.fresh(&b)?;
        Ok(p)
    }
    pub fn merge(&self, p: &Plan, message: &str, c: &Cancel) -> Result<String> {
        let _lease = Lease::take(&self.snap.location)?;
        let b = Backend::new(&self.snap, c)?;
        if self.preview(&p.source, c)? != *p {
            return Err(Failure::Stale.into());
        }
        let r = &p.relationship;
        let id = match p.strategy {
            Strategy::Current => return Ok(r.left.clone()),
            Strategy::Conflicts => return Err(Issue::Conflict),
            Strategy::FastForward => r.right.clone(),
            Strategy::ThreeWay => {
                let info = p.identity.as_ref().ok_or(Failure::Identity)?;
                if message.trim().is_empty() || message.contains('\0') || message.len() > 65536 {
                    return Err(Failure::Message.into());
                }
                let (strategy, tree, _) = plan_tree(&b, r, false)?;
                if strategy != p.strategy || tree != p.tree {
                    return Err(Failure::Stale.into());
                }
                let mut msg = tempfile::tempfile()?;
                writeln!(msg, "{}", message.trim())?;
                msg.rewind()?;
                let mut cmd = isolated(&b, &["commit-tree", &tree, "-p", &r.left, "-p", &r.right]);
                cmd.env("GIT_AUTHOR_NAME", &info.author.name)
                    .env("GIT_AUTHOR_EMAIL", &info.author.email)
                    .env("GIT_COMMITTER_NAME", &info.committer.name)
                    .env("GIT_COMMITTER_EMAIL", &info.committer.email)
                    .stdin(msg);
                let id = text(&process::run(&mut cmd, Policy::Commit, c)?)?
                    .trim()
                    .to_owned();
                if !oid(&id)
                    || !b.run(&["cat-file", "commit", &id], &[])?.starts_with(
                        format!(
                            "tree {tree}\nparent {}\nparent {}\nauthor ",
                            r.left, r.right
                        )
                        .as_bytes(),
                    )
                {
                    return Err(Issue::History);
                }
                id
            }
        };
        self.fresh(&b)?;
        remote::pull::clean(&self.snap, &b)?;
        remote::pull::trees(&b, &[&id])?;
        self.fresh(&b)?;
        if fs::read(b.loc.git_dir.join("HEAD"))?.trim_ascii()
            != format!("ref: {}", p.target).as_bytes()
        {
            return Err(Failure::Stale.into());
        }
        c.check()?;
        remote::pull::advance(&b, &id)?;
        edit::verify(&b, p.target.strip_prefix("refs/heads/"), &id)?;
        Ok(id)
    }
}
