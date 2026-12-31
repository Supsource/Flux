# Conflict resolution

Open **Resolve conflicts** or Shift+F4. Select an unmerged path and inspect all available sources alongside the actual disk result. See [editor](merge-editor.md) and [operation recovery](interrupted-operations.md).

## Identity and sources

Use `flux_git::conflict::Workspace::inspect` with a fresh snapshot and cancellation token. The supervised Git backend reads NUL-delimited unmerged entries from an isolated index. Group native paths into `Stages` with exact modes and object IDs. A missing entry denotes absence. Markers alone never establish a conflict. Open one `Document` at a time with `Workspace::open`. Gitoxide checks object sizes and reads local blobs without checkout.

| Operation | 1 | 2 | 3 |
|---|---|---|---|
| Merge | base | current branch | incoming |
| Cherry-pick | picked parent | current result | picked commit |
| Revert | reverted commit | current result | reverted parent |
| Rebase inspection | original parent | rebased history | replayed change |
| Unidentified | base if present | stage 2 | stage 3 |

A known stash source is exposed separately. Unmerged entries alone cannot identify an external stash apply. For equal regular modes Flux recognizes both modified, both added and either side deleted. Mixed modes, symlinks, gitlinks and other structural layouts require external review. No rename inference or grouped directory resolution. Check related paths before selecting deletion.

## Three-way edits

The worker runs [git merge-file](https://git-scm.com/docs/git-merge-file) on private inputs. Its conflict output supplies candidate regions. Standard and diff3 markers in the working text must match the source blocks for automatic choices. A Region locates a unique unchanged block again in the latest draft. Apply current, incoming or both in the indicated order. Everything outside that range survives. Ambiguous matches, marker-like sources or missing final newlines can disable region actions. Edit manually or review the whole file. Marker checks are conservative and can flag literal examples.

Limits include 4,096 paths, 1 MiB per source, 128 regions and 64 KiB / 1,024 lines for editable UTF-8 LF text. Binary, image and other noneditable bounded regular files use whole-file choices. No image comparison or transcoding. Larger inputs can require external Git.

## Publication

Review the entire result before confirming. Resolution selects Text, Working, Current or Incoming. Choosing an absent side requests deletion. Whole-file replacement loses manual edits in that file. Save writes disk only. Stage uses the reviewed working result. SaveAndStage performs both in order. Resolve remaining markers first.

The writer lease and Git index lock serialize cooperating mutations. Recheck worktree location, ownership, HEAD, operation metadata, configuration, index, path and disk bytes. Reject unsupported conversions. Supported Unix replacements keep a single local preimage and check the displaced bytes. Stage hashes raw content without filters, updates a private index via Git, verifies the complete entry set and publishes through the lock. Verify the fresh index. Only the chosen conflict becomes stage zero or disappears for deletion.

Disk and index publication are separate. A partial failure can leave a saved file with unmerged entries. Reopen and compare disk, index and operation state before acting again. Locks cannot freeze independent filesystem writers. The recovery slot is overwritten by later saves and contains unencrypted content. Ordinary restore guards can prevent use during an operation or after staging. Keep separate copies of irreplaceable work.

## Interactive rebase

Private replay supports a single 100644 text conflict per step. Its stage set lives in a temporary index. Real unmerged files can save separate plaintext checkpoints. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Linked worktrees

Resolve in the affected checkout. Independent stage entries and manual edits are not transferable by switching. A saved resolution checkpoint can block removal or movement across the profile because the original checkout cannot always be inferred from its filename. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stack previews share the single-file text merge resolver and native result editor. Continue recalculates the private tree. The live index stays untouched.
