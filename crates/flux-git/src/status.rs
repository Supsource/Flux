use crate::*;
use gix::diff::index::Change as Staged;
use gix::status::{
    Item,
    index_worktree::{Item as Work, iter::Summary as W},
    plumbing::index_as_worktree::{Change as Delta, EntryStatus},
    tree_index::TrackRenames,
};
use std::collections::BTreeMap;

impl Repository {
    pub fn status(&self, options: Options, cancel: &Cancel) -> Result<Status> {
        cancel.check()?;
        if self.location().worktree.is_none() {
            return Err(Error::Unsupported);
        }
        let repo = self.inner.to_thread_local();
        let tracking = match options.rewrites {
            Rewrites::Disabled => TrackRenames::Disabled,
            mode => TrackRenames::Given(gix::diff::Rewrites {
                copies: (mode == Rewrites::RenamesAndCopies).then_some(
                    gix::diff::rewrites::Copies {
                        source:
                            gix::diff::rewrites::CopySource::FromSetOfModifiedFilesAndAllSources,
                        ..Default::default()
                    },
                ),
                ..Default::default()
            }),
        };
        let status = repo
            .status(gix::progress::Discard)?
            .untracked_files(gix::status::UntrackedFiles::Files)
            .dirwalk_options(|o| {
                o.emit_ignored(
                    options
                        .ignored
                        .then_some(gix::dir::walk::EmissionMode::Matching),
                )
            })
            .tree_index_track_renames(tracking)
            .index_worktree_rewrites(None)
            .index_worktree_submodules(gix::status::Submodule::Given {
                ignore: gix::submodule::config::Ignore::None,
                check_dirty: false,
            })
            .index_worktree_options_mut(|o| o.thread_limit = Some(2))
            .should_interrupt_owned(cancel.0.clone())
            .into_iter([])?;
        let mut files = BTreeMap::<_, FileStatus>::new();
        for item in status {
            cancel.check()?;
            match item? {
                Item::TreeIndex(delta) => {
                    let path = gix::path::from_byte_slice(delta.location())?.to_owned();
                    let f = files.entry(path).or_default();
                    f.index = match delta {
                        Staged::Addition { .. } => Change::Added,
                        Staged::Deletion { .. } => Change::Deleted,
                        Staged::Modification {
                            entry_mode,
                            previous_entry_mode,
                            ..
                        } => {
                            if (entry_mode.bits() ^ previous_entry_mode.bits()) & 0o170000 != 0 {
                                Change::Type
                            } else {
                                Change::Modified
                            }
                        }
                        Staged::Rewrite {
                            copy,
                            source_location,
                            ..
                        } => {
                            f.original =
                                Some(gix::path::from_byte_slice(&source_location)?.to_owned());
                            if copy {
                                Change::Copied
                            } else {
                                Change::Renamed
                            }
                        }
                    };
                }
                Item::IndexWorktree(delta) => {
                    let change = match delta.summary() {
                        Some(W::Added) => Change::Untracked,
                        Some(W::Removed) => Change::Deleted,
                        Some(W::Modified) => Change::Modified,
                        Some(W::TypeChange) => Change::Type,
                        Some(W::IntentToAdd) => Change::Added,
                        Some(W::Conflict) => Change::Conflict,
                        Some(W::Copied) => Change::Copied,
                        Some(W::Renamed) => Change::Renamed,
                        None if matches!(&delta,Work::DirectoryContents{entry,..} if matches!(entry.status,gix::dir::entry::Status::Ignored(_))) => {
                            Change::Ignored
                        }
                        None => continue,
                    };
                    let path = gix::path::from_byte_slice(delta.rela_path())?.to_owned();
                    let f = files.entry(path).or_default();
                    f.worktree = change;
                    if let Work::Modification {
                        status: EntryStatus::Change(Delta::SubmoduleModification(sub)),
                        ..
                    } = delta
                    {
                        f.submodule_head =
                            sub.checked_out_head_id.map(|id| ObjectId(id.to_string()));
                        let mut state = Submodule {
                            new_commit: sub.index_id != sub.checked_out_head_id,
                            tracked: false,
                            untracked: false,
                        };
                        for entry in sub.changes.into_iter().flatten() {
                            if matches!(entry, Item::IndexWorktree(Work::DirectoryContents { .. }))
                            {
                                state.untracked = true
                            } else {
                                state.tracked = true
                            }
                        }
                        f.submodule = Some(state);
                    }
                }
            }
        }
        cancel.check()?;
        let mut summary = Summary::default();
        let mut rows = (!options.summary_only).then(|| Vec::with_capacity(files.len()));
        for (path, mut f) in files {
            if f.worktree == Change::Conflict {
                f.index = Change::Conflict;
                summary.conflicts += 1
            } else {
                summary.staged += usize::from(f.index != Change::Clean);
                match f.worktree {
                    Change::Untracked => summary.untracked += 1,
                    Change::Ignored => summary.ignored += 1,
                    Change::Clean => (),
                    _ => summary.unstaged += 1,
                }
            }
            if let Some(rows) = &mut rows {
                f.path = path;
                rows.push(f)
            }
        }
        Ok(Status {
            summary,
            files: rows,
        })
    }
}
