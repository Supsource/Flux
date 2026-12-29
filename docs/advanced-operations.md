# Reviewed local operations

In History (F3), select a commit and press Space or right-click. Choose Cherry-pick, Revert, Soft reset or Mixed reset. For replay, Queue / remove commit builds an ordered selection. A nonempty queue replaces the single selection. Inspect the exact sequence before confirming. Leaving History clears the queue. The palette opens the same previews. No keyboard shortcut publishes directly.

| Request | Branch | Index | Disk |
| --- | --- | --- | --- |
| Pick | New commits in selection order | Final tree | Final tree |
| Revert | New inverse commits in selection order | Final tree | Final tree |
| Soft | Reviewed target | Unchanged | Unchanged |
| Mixed | Reviewed target | Target tree | Unchanged |

Reset can move published work out of the branch. It does not publish, contact an upstream, change tracking or populate ORIG_HEAD. Mixed requires the index to match HEAD. A file absent from the target can become untracked. Hard reset is unavailable. Use the [recovery point](recovery.md) to create a separate branch at the prior tip.

## Engine contract

The public types in `flux_git::advanced` extend `branches::Catalog`. On a worker, call `prepare(Request, &Cancel)`, show the returned Preview and send it to `execute` only after confirmation. The private fields bind the worktree, branch, HEAD, index result, paths, trees, identity, timestamp and ordered steps. The UI shows paths and step subjects. There is no full synthetic patch viewer or message editor for a replay.

Gitoxide reads repository state and commit objects. Supervised Git plumbing provides compatible index and transaction semantics. Preparation uses a temporary index and separate object directory with read access to repository objects. Execution takes the shared lease and reconstructs the plan against current inputs. This can write unreachable objects even if publication is later rejected. The engine checks tree and parent headers before publishing new commits. A real index lock and prepared ref transaction protect publication. Checkout uses two-tree read-tree with updates and a refreshed private index. Git verifies preimages, then Flux checks the worktree, index tree and tip. A verification-only HEAD transaction ends with abort to avoid a spurious zero-ID reflog entry on Apple Git 2.39.5.

Replay accepts up to 16 distinct full commit IDs, with zero or one parent each. A root uses the empty tree. Each pick combines parent, running result and source. Revert exchanges source and parent. Git's three-tree index merge must resolve without unmerged entries. Changes to separate lines of the same file can still be refused. There is no textual auto-resolution, merge mainline, empty-step skipping or resumable sequencer. Picks preserve the source author and use the current committer. Reverts use local identity. All steps are prepared before moving HEAD once.

## Boundaries

Use an owned, complete SHA-1 working repository with a local branch, ordinary UTF-8 regular files, usable identity and supported configuration. Replay needs a fully clean worktree including ignored files. The engine rejects unsupported conversions, custom filters, hook or signing requirements, sparse or special index states, shallow history, unsupported submodules, locks and active operations. A sequencer directory blocks mutation even without a specific in-progress marker. Plans are limited to 512 distinct paths and process output limits. [Stashes](stashes.md) have additional rules.

The desktop reuses cancellable history jobs with generation checks for reads and the shared branch writer for publication. Cancellation after the recovery boundary cannot safely interrupt checkout. Late cancellation can therefore report completion. Files, index and refs cannot be updated atomically together. A crash, external edit or subprocess failure can leave partial effects. Inspect the actual state and the recovery record before deciding what to do. Flux never automatically retries, rolls back, stashes or pushes.

## Conflict workflows

Single conflicting pick and revert use a separate ManualPlan. Multi-commit replay still requires clean previews. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Request::Rebase adds grouped output commits and private text pauses to the existing calculation and guarded publication path. Ordinary Pick and Revert queues retain their previous restrictions. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

[Manual bisect](bisect.md) only moves the checkout on explicit request. End it before starting replay or resetting a branch to avoid stale session state.
