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
