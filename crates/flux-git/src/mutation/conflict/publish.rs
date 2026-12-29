use super::index::Disk;
use super::*;
pub enum Resolution {
    Text(String),
    Current,
    Incoming,
    Working,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Save,
    Stage,
    SaveAndStage,
}
impl Document {
    fn validate(&self, c: &Cancel, disk: &Disk) -> Result<()> {
        let w = &self.workspace;
        let s = &w.snap;
        if state(s, c)? != w.state || index::disk(&s.location, &self.path, c)? != *disk {
            return Err(Failure::Stale);
        }
        let b = Backend::new(s, c)?;
        if s.metadata.head.commit().is_none_or(|v| v.id.0.len() != 40)
            || !matches!(
                w.operation(),
                None | Some(Operation::Merge | Operation::CherryPick | Operation::Revert)
            )
            || b.loc.git_dir.join("sequencer").try_exists()?
        {
            return Err(Failure::Operation);
        }
        if entries(&b)? != w.files {
            return Err(Failure::Stale);
        }
        let cfg = b.config()?;
        b.check_index_hooks(&cfg)?;
        if cfg.keys().any(|k| {
            k.starts_with("include") || k == "core.worktree" || k == "extensions.worktreeconfig"
        }) || b.loc.common_dir.join("config.lock").try_exists()?
            || b.loc.git_dir.join("HEAD.lock").try_exists()?
        {
            return Err(Failure::Unsupported);
        }
        b.attrs(std::slice::from_ref(&self.path), true)?;
        Ok(())
    }
    pub fn publish(
        &self,
        choice: Resolution,
        action: Action,
        recovery: &Path,
        c: &Cancel,
    ) -> Result<()> {
        let s = &self.workspace.snap;
        let _lease = Lease::take(&s.location)?;
        let mut lock = Lock::acquire(&s.location)?;
        self.validate(c, &self.disk)?;
        let result = match choice {
            Resolution::Text(text) => {
                if !self.editable()
                    || !document::supported(text.as_bytes())
                    || markers(&text)
                    || self.disk.mode == 0
                {
                    return Err(Failure::Selection);
                }
                Disk {
                    mode: self.disk.mode,
                    bytes: text.into_bytes(),
                }
            }
            Resolution::Working => Disk {
                mode: self.disk.mode,
                bytes: self.disk.bytes.clone(),
            },
            Resolution::Current | Resolution::Incoming => {
                let i = if matches!(choice, Resolution::Current) {
                    1
                } else {
                    2
                };
                let stage = self.workspace.files[&self.path].0[i].as_ref();
                Disk {
                    mode: stage.map_or(0, |s| s.mode),
                    bytes: self.sources[i].clone().unwrap_or_default(),
                }
            }
        };
        if let Ok(text) = std::str::from_utf8(&result.bytes)
            && markers(text)
        {
            return Err(Failure::Selection);
        }

        let changed = result != self.disk;
        if changed {
            if action == Action::Stage {
                return Err(Failure::Stale);
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            restore::save_conflict(
                s.clone(),
                self.path.clone(),
                recovery.to_owned(),
                &self.disk,
                &result,
                || self.validate(c, &self.disk),
            )?;
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            {
                let _ = recovery;
                return Err(Failure::Unsupported);
            }
        }
        if action == Action::Save {
            return Ok(());
        }
        let mut stage = || -> Result<()> {
            self.validate(c, &result)?;
            let b = Backend::new(s, c)?;
            let path = backend::raw(&self.path)?;
            let before = b.run(&["ls-files", "--stage", "-z"], &[])?;
            let mut input = format!("0 {}\t", "0".repeat(40)).into_bytes();
            input.extend_from_slice(&path);
            input.push(0);
            let mut expected = vec![];
            if result.mode != 0 {
                let hash = b.run(
                    &["hash-object", "-w", "--no-filters", "--stdin"],
                    &result.bytes,
                )?;
                let id = std::str::from_utf8(&hash).map_err(|_| Failure::Git)?.trim();
                if id.len() != 40 || !id.bytes().all(|v| v.is_ascii_hexdigit()) {
                    return Err(Failure::Git);
                }
                expected = format!("{:o} {id} 0\t", result.mode).into_bytes();
                expected.extend(&path);
                input.extend(&expected);
                input.push(0)
            }
            b.run(&["update-index", "-z", "--index-info"], &input)?;
            let after = b.run(&["ls-files", "--stage", "-z"], &[])?;
            let selected = |row: &&[u8]| {
                row.iter()
                    .position(|v| *v == 9)
                    .is_some_and(|i| row[i + 1..] == path)
            };
            let untouched = |row: &&[u8]| !selected(row);
            if !before
                .split(|v| *v == 0)
                .filter(untouched)
                .eq(after.split(|v| *v == 0).filter(untouched))
                || !after
                    .split(|v| *v == 0)
                    .filter(selected)
                    .eq((result.mode != 0).then_some(expected.as_slice()))
            {
                return Err(Failure::Git);
            }
            lock.publish_checked(s, c, &fs::read(&b.index)?, || self.validate(c, &result))?;
            let verify = || -> Result<()> {
                let fresh =
                    Repository::open(&s.location.root, c)?.snapshot(0, Default::default(), c)?;
                if fresh.location != s.location
                    || Backend::new(&fresh, c)?.run(&["ls-files", "--stage", "-z"], &[])? != after
                {
                    return Err(Failure::Unknown);
                }
                Ok(())
            };
            verify().map_err(|_| Failure::Unknown)?;
            self.workspace
                .complete_stash(&b)
                .map_err(|_| Failure::Partial)
        };
        stage().map_err(|e| {
            if changed && e != Failure::Unknown {
                Failure::Partial
            } else {
                e
            }
        })
    }
}
