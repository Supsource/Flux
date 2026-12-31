# Interrupted operations

Reopen the correct worktree and press Shift+F4. Flux reads Git's current operation markers, HEAD, index and actual files. Review [unmerged stages](conflict-resolution.md) before changing anything. A restart never resumes a command automatically. Saved files and staged entries survive. In-memory editor drafts do not.

## Explicit stops

From Shift+F2 preview a divergent merge. Only a narrow predicted single ordinary file conflict on a clean supported branch qualifies for Catalog::start_merge. Git runs merge with no commit, no fast-forward and no autostash. From History use the reviewed single cherry-pick or revert path. Stashes has Apply with conflicts. Catalog::manual and start_manual require a simple overlapping edit in one regular path. Stash apply requires an unchanged index parent and no extra untracked parent. Flux retains the stash. The normal clean replay workflow remains separate.

The supervisor checks exit status, operation and real stages. Unexpected success or a failed postcheck can mean a mutation already happened. Inspect refs, status and disk before deciding what to do. Never repeat the operation on the strength of a pending entry.

## Review and finish

* After staging every conflict choose Review continuation. Inspect **all** changes including paths staged before opening Flux. The supported single merge, pick or revert may originate externally. Workspace::review requires 1–128 changed paths, no unstaged work, a supported tree, identity and policy. It computes the proposed tree privately. Workspace::finish repeats review under the writer lease and uses Git commit with the reviewed message. Verification checks the tree, parents in order, branch, author, operation and clean result. A pick retains the original author.
* Check safe abort requires an intact Flux stop record matching the source, original tip, operation, index and disk. A merge also checks ORIG_HEAD. Only the unchanged single-path stop can run Git's operation-specific abort. Copy draft text elsewhere first. External stops, changed files, saved resolutions and missing evidence can block abort.
* Staging completes the supported stash resolution without a commit or pop. There is no stash abort. Unknown conflicts get no invented continuation. Rebase remains inspection only. No skip, sequencer continuation, empty replay commit or automatic reset. Use standard Git for unsupported cases after preserving work.

## Records and retention

Worktree-specific refs below refs/flux/recovery retain an old tip or stash object. Pending names identify the action and source. Verified stops add a state digest. Stash matching uses HEAD and conflict identities. Verified completion transitions the record with expected values. Ordinary external per-file resolutions do not create a separate operation log. Release completed entries deliberately. The 32-record limit can block new work. Pending records survive uncertainty and can require manual investigation if outside tools finish the operation. This is partial reconciliation. Ref retention does not preserve arbitrary file bytes or guarantee rollback. See [recovery](recovery.md).

## Interactive rebase

A Flux planner pause can be reopened with R from History after saving a checkpoint. External Git rebases remain inspection only. Never run a Git continuation command for a private preview. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

Flux-owned [bisects](bisect.md) reopen via History **G**. Native Git bisects remain under external control, including no-checkout sessions.

## Linked worktrees

The worktree inspector reports the selected checkout’s operation. Return to that checkout for recovery. In-progress sequencers, merges, bisects and competing locks may prevent administrative changes to the family. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stack interruption appears under F1. Compare all original and proposed IDs, then use [reconciliation](recovery.md). An uncertain write must never be retried blindly.

## Hosted stacks

A pending [hosted intent](stack-synchronization.md) is separate from an in-progress Git sequencer. Reopen the original stack and account. Inspect remote effects before continuing. Aborting local work cannot undo server changes.
