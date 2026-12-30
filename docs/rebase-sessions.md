# Rebase sessions and recovery

## Two boundaries

During planning Flux runs a typed sequence against a temporary Git index and object directory. The attached branch and real index stay in place. A pause refers to this simulation. There is no detached checkout or live Git rebase to clean up. Rebuilding the plan can reproduce an earlier stop. Other repository work can invalidate the plan. Never run git rebase --continue for a private planner pause.

During publication the worker acquires the common writer lease and reconstructs the reviewed result. It can create unreachable objects before moving refs. Flux creates a pending [recovery ref](recovery.md) at the original tip before changing the checkout. A verified update records completion. Files, index and branch cannot change atomically as a unit. If interrupted, inspect the original and planned tips, HEAD, index and files. Do not repeat the write automatically. Recover the original on a separate branch. Pending and uncertain records cannot be released through the UI. Cancellation before the critical section can stop the operation. Later cancellation can report completion.

An external Git rebase remains external. Inspect its actual stages with Shift+F4. External todo files are never executed, rewritten or removed. Use standard Git outside Flux for its transitions. Flux does not infer completed instructions from external files or attempt automatic rollback.

## Explicit checkpoints

S or Save checkpoint stores a local **plaintext** snapshot of the plan and current pause text. Save again after edits and before leaving or switching tabs. No autosave or crash guarantee. R opens the saved plan for this worktree. Preview again to validate the branch, original chain, destination, worktree and clean status. Conflict answers bind the commit, running tree and exact staged entries including path. Matching text opens in the result editor. Use Copy checkpoint text for review to salvage a mismatched draft. Copying places source on the system clipboard. No checkpoint writes directly to the checkout. Abort twice to delete a saved plan. Verified publication attempts to remove the corresponding revision. Cleanup failure leaves it for review.

Ordinary unmerged files use a separate workflow. In Shift+F4 choose Check saved draft, then Restore in editor for a matching draft or Copy stale draft for review. Save local draft stores the current text independently of Save Result or Stage. Delete draft requires confirmation. Successful publication attempts to remove a matching saved draft. A changed identity keeps the stale draft. Resolving externally or moving a repository can leave orphaned files.

## Storage contract

Under the application data directory, rebase-v1 holds one checkpoint per worktree and resolution-v1 one per worktree and path. Native path hashes separate linked worktrees. Each directory admits up to 32 files, with 3 MiB per rebase and 512 KiB per standalone draft. Records carry version, generation and timestamp. Standalone matching also checks HEAD, operation state, stage modes and IDs, disk mode and content. Invalid records block replacement. No automatic eviction. Back up drafts before manually handling orphaned or unreadable files.

The desktop holds the profile lock. Workers check revisions under the common lease and persist a synchronized temporary file by rename. Unix uses private creation modes and syncs the directory after replacement. Other platforms rely on profile access controls. Data is unencrypted and unauthenticated. Do not share the profile. Treat previews as untrusted and inspect every resolution. Never store drafts in preferences, diagnostics, command arguments or the journal.

## Historical investigation

[Bisect](bisect.md) reuses worktree identity but stores separate checkpoints for accepted decisions. Saving rebase drafts remains explicit. A delayed editor save could race a newer revision.

## Linked worktrees

Rebase checkpoints include checkout paths. Resolve saved sessions before relocation. Worktrees neither transfers checkpoints nor resumes or rewrites history automatically. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stack checkpoints use a separate family book and pin the originating checkout. They do not advance an interactive rebase or invoke Git sequencer commands.
