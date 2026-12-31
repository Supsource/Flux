# Reflog and recovery

Open Reflog from Stashes or the palette. Leave the branch blank for worktree HEAD or supply a local branch name. Search / reload reads the newest 4 MiB and at most 2,048 complete rows, then filters locally. Truncation is indicated. Entries expose the actor, Unix timestamp, message and old and new IDs. Missing logs may be disabled or expired. Malformed or changing logs may fail inspection. A zero ID marks absence. A reflog entry alone cannot keep an expired object alive.

Use Show in graph or Compare objects to inspect available commits. Choose Create recovery branch, verify the exact target and give it a new name. For a reflog movement you can also branch at the previous object. Keep the current checkout intact. Use the normal branch workflow separately if a switch is needed. Inspect the index and disk before considering any reset. Recovering a commit cannot reconstruct arbitrary unstaged contents.

## Journal and retention

Recovery lists the advanced operations recorded by this worktree. It is separate from external Git reflogs and earlier Flux actions such as stage, commit and fetch. Its local Git namespace is

`refs/flux/recovery/<SHA-256 of native Git directory path>/<Unix nanoseconds>-<operation>-<state>-<target>`

The ref points to the prior tip for replay and resets, or the stash object for stash operations. The target field records the planned tip or new stash. Only the ref value has a reachability guarantee. Repositories moved to a different directory may leave older refs outside the current view. Linked worktrees have distinct namespaces in shared storage. These records are local metadata, not authenticated evidence.

Before changing refs or files, Flux creates a pending ref with an expected missing value. It then replaces it via a Git transaction with a complete, partial or uncertain record. A pending record surviving restart may indicate interruption. Check HEAD, branch, index, files and stash list against the protected and target IDs. Preserve both versions on separate branches when useful. Never assume a failed operation had no effects. There is no automatic repair, crash rollback, background reconciliation or repeat execution.

At 32 records per worktree further advanced writes stop. Select a completed entry and choose Release recovery point, then confirm. This verifies the exact saved value and removes only that anchor. Unresolved entries cannot be released in Flux. There is no time-based eviction or automatic garbage collection. Object sizes and the number of worktrees affect storage. Keep an independent backup for critical data.

Refs use normal Git permissions and can retain uncommitted source. No separate plaintext content log is created. External tools such as mirror pushes, backups and commands using all refs may include these objects. Flux's ordinary branch list and explicitly targeted pushes exclude this namespace. Do not mirror a repository containing private recovery data. Never use recovery as secret storage.

[Recovery view](screenshots/advanced-recovery-light.png) · [Revert review](screenshots/advanced-revert-dark.png)

Choose Verify current state for a fresh read of HEAD, target equality, index tree, status path count and whether the saved object occurs in the recent stash slice. This does not classify an operation as successful or release the anchor. The recorded target for stash creation is a stash ID, so HEAD normally differs.

## Conflict workflows

Pending conflict refs protect the original tip or stash. Single-file preimages share the ordinary recovery slot and can be inaccessible during conflict or after index changes. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Rebase entries protect the previous branch tip. A planner checkpoint protects a saved plan and text separately. Use a new branch at the old tip to recover history. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

The [bisect checkpoint](bisect.md) records pending checkout intent. Preserve the original-tip recovery ref and checkpoint if switching fails. Reinspect HEAD and files before further writes.

## Linked worktrees

The separate worktree-v1 record is keyed by the common directory. Reopen Worktrees, inspect both paths and actual Git state, then explicitly acknowledge the result. [Example with a simulated interrupted record](screenshots/worktrees-recovery.png). Clearing a receipt neither retries nor rolls back Git. See [worktree lifecycle and limits](worktrees.md).

## Local stack recovery

A family book records original and proposed metadata, checkout, time, expected inputs and the old and proposed tips of each affected branch. A pending record precedes recovery ref creation. A separate create-only transaction under refs/flux/stacks/<revision>/<index> protects all originals before real object preparation. Names are local to a repository. A collision blocks the transaction. No existing anchor is replaced. The prepared branch transaction verifies the backups and all input refs with exact values. Postflight rereads those refs before saving completed metadata. Real objects and protection refs can remain after rejection. There is no transaction spanning Git, the profile filesystem and external worktree processes.

After an uncertain outcome, refresh Stacks and inspect expected and observed tips. **Reconcile** never retries publication. All old tips retain prior metadata. All new tips with verified protection and unchanged supporting refs allow the proposed metadata to be saved. Mixed, missing or unexpected values need manual investigation. Preserve the profile and Git directory. Use git show-ref and git reflog locally to inspect the result. Unrelated Git commands outside this workflow are not blocked by the pending record.

**Recovery** creates a new local branch from one exact verified original tip at a time. It never forces an existing branch back, rewrites worktree files or restores the old dependency file automatically. Protection does not cover uncommitted content or edits to local organization. A missing or changed anchor blocks this workflow. No direct multi-branch rollback or automatic expiry. The current cap is 32 receipts or 8 MiB for the combined family file. Full storage stops new previews. Private refs can be included by external mirror commands.

## Hosted stacks

Use **Archive receipt** on a completed local stack publication after verifying its original anchors. Active checkpoints or pending local publication block archival. A versioned copy goes to the family file’s sibling .archive directory as `<id>.json` before removal from the active list. The directory accepts up to 256 entries. Only identical existing files are reusable. No object bytes are exported or protection refs deleted. Manual restoration requires the original Git objects. Never include private refs in a mirror push.

[Hosted intents](stack-synchronization.md) survive separately. Preserve the profile, transport journal and submission reservations. Inspect the exact remote head for Git uncertainty and the actual PR number, endpoints and contents for API uncertainty. Reconcile matching observations under the original identity. If they disagree, stop for manual investigation. Local recovery cannot undo provider writes or notifications. No automatic hosted pruning or rollback.
