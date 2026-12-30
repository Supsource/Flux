# Branches

Click the current branch or press **F2**. Search by name, full ref, remote, upstream or commit subject. Matching prefers substrings over ordered characters. Use ↑ and ↓ in search, Enter to review, Tab to visit controls and Escape to close. Reviewing a branch never authorizes checkout. A remote selection opens Create, a tag opens an explicit detached review and the current branch opens management.

Use **Shift+F2**, Repository → Manage branches or the command palette for the full panel. Select a row before choosing an action. Use the filters for local, remote, favorites, recent, tracking, no upstream, other worktrees and tags. Group paths sorts by ref and shows slash components as breadcrumbs. It does not change refs. Flat mode prioritizes current, favorites and the last twelve Flux checkouts. Missing favorite refs disappear from the list. Reusing an externally deleted name can revive its preference.

Remote rows reflect local tracking tips. Only a symbolic remote HEAD supplies a default hint. It can be stale. Choose Compare upstream on a tracked row for counts against the local tracking tip. Use **F4** to check the current upstream and divergence, fetch explicitly, configure tracking or publish. Nothing in this picker contacts a server. See [remote operations](remote-operations.md) for session freshness and publication recovery.

## Engine and lifetime

The public synchronous API is in `flux_git::branches`. Pass a full inspected snapshot and cancellation token to `Catalog::inspect`. Gitoxide checks ownership, repository identity, HEAD, references and status. Supervised Git 2.39+ supplies sorted for-each-ref output and a worktree list. Up to 512 refs, summaries are read in the batch. Above that threshold Flux separates peeled tags from compact branch records and omits branch author, date and subject. Subject matching is limited to available summaries. Use History to inspect individual commits. Entry uses an exact full ref and commit ID. Symbolic pointers are hints, never mutable local branches. A detached commit appears as HEAD. The UI provides an empty explanation for unborn HEAD without refs.

Search uses precomputed text. The virtual list creates controls for visible rows. Catalog and comparison state belong to the active repository. Replacement jobs cancel older reads and discard late generations. Reopening an unchanged snapshot can reuse the catalog. Refresh explicitly after external config or linked checkout changes. Metadata is advisory until execution.

`Catalog::apply` takes a selected full identity and an Edit. Arbitrary revision expressions are not accepted. A complete 40-digit commit ID can override a create or detach source. Supported tags resolve to commits. Local names use a conservative subset of [Git ref syntax](https://git-scm.com/docs/git-check-ref-format). Flux checks case-folded names, parent and child collisions and existing branch settings. Git checks the final spelling. The prepared ref transaction uses literal arguments, no dereferencing and no force.

## Mutations and recovery

| Operation | Behavior |
|---|---|
| Create | Select the source then Create from here. Create-only publication precedes optional tracking and optional switch. A partial failure retains the new branch. No automatic publication. |
| Switch | Require a clean index and disk including untracked and ignored paths. Inspect Working changes if blocked. Git switch uses no guessing, no forced checkout, no ignored-file overwrite and no submodule recursion. |
| Detach | Review the destination explicitly. Before leaving detached HEAD, create a local branch at that commit to preserve its reachability. |
| Rename | Git branch -m handles local section migration, upstream and reflog behavior. Flux checks the new tip then migrates favorites and recents. A server branch keeps its name. |
| Delete | Require another attached current branch and a tip reachable from it. Verify the retained target and delete the exact reviewed old tip together. Existing branch configuration is retained. A stale section can prevent name reuse until reviewed externally. |
| Merge | See [merge checks](merging.md) and [comparison semantics](branch-comparison.md). |

The common-directory writer lease covers linked checkouts. Git worktree occupancy and active operation state restrict writes. Linked rebase, sequencer and bisect markers block edits conservatively. A config or index lock is never removed to make progress. Cancel requests stop cooperative preparation. Once a checkout or publication starts, wait for completion or inspect the uncertain result before acting again. Git owns switch and rename locking. There is no atomic reservation across all external writers and checkout files.

After successful edits the profile can remember the last deleted name and tip, plus one previous HEAD scoped to the originating worktree. Create offers these as optional commit sources. Use a free name and review the full ID before creating a new reference. Records retain no objects. They can be replaced by later operations or lost on storage failure. There is no automatic undo or reset. If interrupted, inspect status, refs, config and reflogs with trusted Git. Reflog availability and retention vary. Unmerged deletion is unavailable.

The MIT implementation uses established desktop conventions, including [JetBrains branch favorites](https://www.jetbrains.com/help/idea/manage-branches.html) and [GitKraken contextual actions](https://help.gitkraken.com/gitkraken-desktop/branching-and-merging/). Flux separates selection from review to keep destructive actions out of search activation.

## Native macOS captures

[Toolbar](screenshots/branch-toolbar.png) · [Picker](screenshots/branch-quick.png) · [Dark manager](screenshots/branch-manage.png) · [Light manager](screenshots/branch-light.png) · [Remote tracking](screenshots/branch-remote.png) · [Switch](screenshots/branch-switch.png) · [Create](screenshots/branch-create.png) · [Rename](screenshots/branch-rename.png) · [Delete](screenshots/branch-delete.png) · [Linked checkout](screenshots/branch-worktree.png)

Only disposable repositories and a separate profile were used. Several views were reached with a temporary native driver. Captures document representative states during testing.

[Dirty detached checkout](screenshots/branch-dirty.png) · [Create a tracking branch](screenshots/branch-tracking.png) · [10,013 entries](screenshots/branch-scale.png)

The final local QA run exercised a detached checkout with an unstaged file and two local remotes. The manager blocked switching. Keyboard confirmation created a local branch tracking archive/legacy while preserving the unstaged file and detached HEAD. The large fixture added 10,000 packed local refs pointing to one existing commit. The [benchmark](benchmarks.md#phase-8) uses distinct commits.

## [Commit history](history.md)

Actions in the inspector pass a full commit ID into the existing create and detach forms even when the branch catalog is loading asynchronously. Verify the source override before confirmation. The reference shown as the initial selection can differ from the override. Branch creation starts with switching and tracking disabled.

## [Advanced local operations](advanced-operations.md)

Recovery, stash-base and previous-reflog targets open existing local branch creation at a full commit ID. Branch creation, switch and subsequent application require separate decisions. Recovery refs stay outside the ordinary branch catalog.

## Interactive rebase

Rewrites require an attached eligible local branch. A copied destination ID is fixed even when a branch label later moves. No other branch is automatically updated. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Pull request integration

Pull review never switches branches. Use the existing branch workflow independently for locally available heads. Automatic checkout of pull refs is unsupported.

## Development links

The optional issues map in branch organization defaults to empty for existing profiles. Its full-ref keys track Flux rename and delete operations. Treat [associations](issues.md) as historical local metadata. The branch manager shows the issue number, numeric repository and original commit prefix when a matching hosting association is present. A unique association in the loaded catalog can suggest a published head for review.

## Linked worktrees

Shift F2 exposes Show worktree for occupied branches. New worktree from tip pins a local or remote-tracking tip without publication. An occupied branch cannot be reused for another attached checkout. The manager compares the selected reference only if its tip still matches. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Use Stacks in the branches panel. Creating a branch at a member tip leaves adoption explicit. External rename or deletion requires reviewing membership again.
