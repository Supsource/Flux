# Local branch stacks

A stack is a named sequence of ordinary local branches above a local base. Order expresses intent. Git ancestry describes what has actually happened. Flux keeps both visible because a parent can advance, be amended or disappear outside the application.

## Walkthrough

1. In a repository with a committed base, open **Manage stacks** from the palette, Repository menu or **F1**. **Shift F1** opens compact navigation. Use **New stack** (N), name it and review the base. Enter previews a form. Shift Enter accepts a metadata proposal.
2. **Append branch** (A) adopts an existing local branch by name. Start with the branch closest to the base. For a new branch use Branches or **Branch at tip**, then explicitly adopt it. Creation and adoption are separate confirmations. The proposed starting point is the unique merge base at adoption. Inspect it carefully, especially for a branch that already diverged. Flux cannot reconstruct an earlier dependency from a branch name.
3. Left and right switch stacks. Up and down select a member. Enter opens the parent comparison. **Compare base** includes cumulative changes up to that member. These are direct committed endpoints. Switch to merge-base mode for changes since divergence. History opens the selected tip. Worktrees routes to the existing branch context. A worktree badge reports occupancy from the last catalog scan. Refresh to inspect external changes.
4. **Insert** adds an existing member immediately before the selection. Remove, Rename and Forget change local organization only. **Split here** puts a suffix under the same external base. **Move leaf** transfers the final member to another named stack in the same family. Both retain recorded boundaries. The new dependencies may require a separate replay. There is no general combine or arbitrary subtree transfer.
5. **R** previews [restacking](restacking.md). Earlier and Later exchange adjacent members and prepare descendants together. Use **Restack from here** on the child of an amended parent. Review the proposed order and old and new IDs. Tab to an action and press Enter. Escape leaves the panel. Save private edits first.

## Identity and persistence

The framework-independent API lives in `flux_git::advanced::stacks`. Open a Workspace from an owned snapshot, profile directory and cancellation token. Inspect stacks, catalog and health. Use propose then accept for Edit, or draft then preview for Order. A Proposal belongs to one catalog. Reopen after a save. compare takes the stack ID, zero-based member index and cumulative flag.

The profile stores a version 1 JSON book in stacks-v1, keyed by SHA-256 of the native common directory path. The book checks its exact common path on read. Linked checkouts share declarations. A checkpoint also binds to one administrative Git directory. Moving a family, reusing a former path or changing profiles needs manual review. This path identity cannot detect an identical clone substituted at the same path. JSON requires representable paths. No legacy registry rewrite or automatic migration of unknown data occurs. Invalid, newer, oversized or symlink files block normal updates. The profile lock, family writer lease, revision comparison and synced temporary replacement protect cooperating writers.

Stack and member IDs derive from monotonically increasing family revisions. Adjacency encodes the single parent. The first parent is the base. Full local refs identify branches. A branch may occur once, cannot also be a base, and names are checked for case collisions. Multiple stacks may share a base. Up to 64 stacks with 16 members each fit the model, subject to the 8 MiB book limit. No cyclic or multi-parent structure, cross-family transfer, remote base, automatic adoption or repository-resident dependency file.

## Observed state

The health worker compares each declared pair and the recorded endpoints. It reports missing, empty, aligned, diverged, moved or rewritten relationships and new commits. Counts are commits unique to the child relative to today's parent. A remote hint means a configured upstream or matching remote-tracking tip. A local issue label requires the existing account and repository association. No network access occurs. If an original object has expired, inspection can be unavailable. A rename is a missing ref until explicitly repaired through removal and adoption. Reusing a name does not prove continuity. Flux rejects replay if the old member tip is absent from its recorded linear range.

The overlay owns one catalog, selected health rows and one review. It cancels obsolete reads, rejects late generations, checks checkout identity and refreshes after writes. A panel is a snapshot. There is no continuous scan of inactive worktrees. Reopen or refresh before making decisions. Expensive operations run on GPUI workers. Graph edges remain Git parent edges.

## Native examples

See [light](screenshots/stacks-light.png), [dark](screenshots/stacks-healthy.png), [compact](screenshots/stacks-compact.png), [creation](screenshots/stacks-new.png), [adoption](screenshots/stacks-adoption.png), [multiple stacks and a linked checkout](screenshots/stacks-gate.png), [parent comparison](screenshots/stacks-parent.png) and [cumulative comparison](screenshots/stacks-cumulative.png). These are macOS development captures from disposable repositories.

## Design references

[Graphite](https://graphite.com/docs/command-reference) and [GitButler](https://docs.gitbutler.com/features/branch-management/stacked-branches) informed explicit dependencies. [Sapling](https://sapling-scm.com/docs/commands/restack/) illustrates descendant restacking. [StGit](https://stacked-git.github.io/guides/tutorial/) illustrates ordered changes. Flux uses ordinary Git branches, profile-local intent and explicit local review. These tools are not runtime dependencies.

Longer stacks page five rows at a time. Arrow navigation follows the selected member across pages. See the [first page](screenshots/stacks-page.png) and [last page](screenshots/stacks-last.png) of a synthetic 16-member chain. See also [stale input rejection](screenshots/stacks-stale.png), [base change with an occupied member](screenshots/stacks-basepreview.png) and [measurements](benchmarks.md#phase-13b).

[Quick navigation](screenshots/stacks-quick.png) and [opening a linked member](screenshots/stacks-member.png) use the same local fixture. The latter shows one unstaged edit preserved across inspection.

## Hosted stacks

Choose GitHub stack with H for [explicit associations](stacked-pull-requests.md). Removing a member changes local topology only. Archive receipt exports a completed local record while retaining its protection refs.
