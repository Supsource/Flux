use super::*;

impl State {
    pub(super) fn check_pull(&self, b: &Backend, name: &str, target: &str) -> Result<()> {
        self.local_branch()?;
        if !self
            .upstream
            .as_ref()
            .is_some_and(|(n, t)| n == name && t == target)
        {
            return Err(Issue::Missing);
        }
        let cfg = b.config()?;
        b.check_index_hooks(&cfg)?;
        if cfg.keys().any(|k| {
            k.ends_with(".mergeoptions")
                || k.starts_with("merge.")
                || (k.starts_with("submodule.")
                    && k != "submodule.recurse"
                    && k != "submodule.active")
                || matches!(
                    k.as_str(),
                    "core.attributesfile"
                        | "core.worktree"
                        | "core.sshcommand"
                        | "core.alternaterefscommand"
                )
        }) || b.loc.common_dir.join("hooks/post-merge").try_exists()?
            || b.loc.common_dir.join("info/attributes").try_exists()?
        {
            return Err(Issue::Hooks);
        }
        let local = b.run(&["config", "--local", "--name-only", "--list"], &[])?;
        if text(&local)?
            .lines()
            .any(|k| k.starts_with("filter.") || k == "core.splitindex")
        {
            return Err(Issue::Hooks);
        }
        let files = b.run(&["ls-files", "--stage", "-z"], &[])?;
        let mut paths = Vec::new();
        for item in files.split(|b| *b == 0).filter(|v| !v.is_empty()) {
            if !item.starts_with(b"100644 ") && !item.starts_with(b"100755 ") {
                return Err(Issue::Hooks);
            }
            let (_, file) = text(item)?.split_once('\t').ok_or(Issue::Hooks)?;
            paths.push(file.into());
        }
        b.attrs(&paths, true)?;
        if self
            .snapshot
            .status
            .as_ref()
            .and_then(|s| s.files.as_ref())
            .is_none_or(|f| !f.is_empty())
            || !process::run(
                b.cmd(&[
                    "status",
                    "--porcelain=v1",
                    "--ignored",
                    "--untracked-files=all",
                    "-z",
                ])
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env(
                    "GIT_CONFIG_GLOBAL",
                    if cfg!(windows) { "NUL" } else { "/dev/null" },
                ),
                Policy::Index,
                &b.cancel,
            )?
            .is_empty()
            || b.run(&["ls-files", "-v", "-z"], &[])?
                .split(|v| *v == 0)
                .any(|v| !v.is_empty() && !v.starts_with(b"H "))
        {
            return Err(Issue::Dirty);
        }
        Ok(())
    }
    pub(super) fn integrate(&self, b: &Backend, next: Option<&str>) -> Result<Outcome> {
        let new = next.ok_or(Issue::AfterFetch)?;
        let old = self.tip.as_deref().ok_or(Issue::AfterFetch)?;
        match counts(b, old, new).map_err(|_| Issue::AfterFetch)? {
            Divergence::Counts { behind: 0, .. } => return Ok(Outcome::Current),
            Divergence::Counts { ahead: 0, .. } => {}
            Divergence::Counts { .. } => return Err(Issue::Diverged),
            _ => return Err(Issue::AfterFetch),
        }
        let (name, target) = self.upstream.as_ref().ok_or(Issue::AfterFetch)?;
        let preflight = || -> Result<()> {
            let repo = validate(&self.snapshot, &b.cancel)?;
            if config::read(b, &self.snapshot)?.0 != self.stamp
                || !repo.metadata(&b.cancel)?.references.iter().any(|r| {
                    r.name == format!("refs/remotes/{name}/{target}").as_bytes()
                        && r.target.0 == new
                })
            {
                return Err(Issue::AfterFetch);
            }
            self.check_pull(b, name, target)?;
            for tree in [old, new] {
                let rows = b.run(&["ls-tree", "-rz", tree], &[])?;
                let mut paths = vec![];
                for entry in rows.split(|v| *v == 0).filter(|v| !v.is_empty()) {
                    if !entry.starts_with(b"100644 blob ") && !entry.starts_with(b"100755 blob ") {
                        return Err(Issue::Hooks);
                    }
                    let (_, path) = text(entry)?.split_once('\t').ok_or(Issue::History)?;
                    if path.split('/').any(|part| {
                        part.eq_ignore_ascii_case(".gitattributes")
                            || part.eq_ignore_ascii_case(".gitmodules")
                    }) {
                        return Err(Issue::Hooks);
                    }
                    paths.push(path.into())
                }
                b.attrs(&paths, true)?;
            }
            validate(&self.snapshot, &b.cancel)?;
            Ok(())
        };
        preflight().map_err(|_| Issue::AfterFetch)?;
        // Git owns checkout and ref locking. Never kill a checkout on user cancellation.
        let mut cmd = b.cmd(&[
            "merge",
            "--ff-only",
            "--no-overwrite-ignore",
            "--no-autostash",
            "--no-edit",
            "--no-stat",
            new,
        ]);
        cmd.env_remove("GIT_INDEX_FILE")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            );
        process::run(&mut cmd, Policy::Commit, &Cancel::default())
            .map_err(|_| Issue::Integration)?;
        let c = Cancel::default();
        let repo = crate::Repository::open(&b.loc.root, &c).map_err(|_| Issue::Integration)?;
        let refreshed = repo
            .snapshot(0, Default::default(), &c)
            .map_err(|_| Issue::Integration)?;
        if refreshed
            .metadata
            .head
            .commit()
            .is_none_or(|h| h.id.0 != new)
            || refreshed.metadata.head.branch() != self.snapshot.metadata.head.branch()
            || refreshed
                .status
                .as_ref()
                .and_then(|s| s.files.as_ref())
                .is_none_or(|f| !f.is_empty())
        {
            return Err(Issue::Integration);
        }
        Ok(Outcome::FastForward)
    }
}
