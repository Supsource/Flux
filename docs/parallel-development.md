# Parallel development

Each registered checkout has its own tab identity. The sidebar filter limits registered entries to the active family. It uses the last verified common directory and does not scan disk. Open **Worktrees** for the live Git catalog, including unregistered siblings. Register, favorite or rename entries without changing Git branch names. Use F11 for quick switching or the command palette for Next worktree and Previous worktree in Git list order. A missing member requires investigation and is never silently relocated.

## Shared and private state

The common object database, branches, tags, remotes and stash stack belong to the family. HEAD, index, pending conflict stages, operation state, files and commit drafts belong to individual checkouts. Editing or staging in one does not stage in another. A shared ref change can affect both. The active checkout has one monitor covering the root and Git directories, with coalesced refreshes. Suspended checkouts have no independent watch loop. Switching performs a full refresh. The manager shows snapshots and does not promise continuous sibling monitoring.

The desktop retains up to three inactive inspections and skips parking large change lists. The history panel may reuse at most 32 hash-checked commit payloads of 64 KiB each, keyed by canonical common directory and full object ID. It checks object headers again on cache hits. Tags, file comparisons, traversal cursors, selections and mutable snapshots are never taken from this cache.

## Working across checkouts

- From **Branches** (Shift F2), select an occupied branch and choose **Show worktree**. **Compare** in the manager opens committed branch comparison against the active HEAD. The selected ref and tip must still match. Equal tips say nothing about local edits. Use Scan status or inspect each checkout separately. Arbitrary working-directory comparison and file transfer are unavailable.
- To bring a commit across, open the destination first. Use the existing History cherry-pick, branch merge or stash review there. Check the source ID and target again. No operation runs merely by switching. Stash pop or drop affects the shared stack.
- In a linked GitHub issue view, **Create worktree** suggests a new branch and records a local issue association on creation. A same-repository PR can offer a detached snapshot if its exact head already appears in the local references. The PR link is contextual, not a persistent synchronization relationship. No fetch, fork checkout, credential transfer or provider write occurs. Review remote links separately on a new entry.
- **Folder** uses the system handler. On macOS the explicit Zed and Terminal actions use the fixed applications in /Applications and /System/Applications/Utilities via /usr/bin/open. No shell command string or setup script is sent. An unavailable application reports failure. External applications may apply their own trust policies. Other editors, configurable executables and Windows/Linux terminal launch are unsupported.
- Keep unsaved work in its original tab. Resolve any interrupted Git or Flux operation there. Follow [worktree recovery](worktrees.md#review-safety-and-recovery) before repeating an uncertain administrative action. Programmatic stacking, automated agents and cleanup policies are outside this phase.

## Native examples

[Family sidebar](screenshots/worktrees-side.png) · [Linked working changes](screenshots/worktrees-edit.png) · [Dark](screenshots/worktrees-restored.png) · [Light](screenshots/worktrees-light.png) · [Switcher](screenshots/worktrees-quick.png) · [Creation](screenshots/worktrees-new.png) · [Registration](screenshots/worktrees-registered.png) · [Status scan](screenshots/worktrees-scan.png) · [Branch navigation](screenshots/worktrees-frombranch.png) · [Comparison](screenshots/worktrees-compare.png) · [Lock](screenshots/worktrees-lock.png) · [Removal review](screenshots/worktrees-removal.png) · [Dirty checkout](screenshots/worktrees-blocked.png) · [Missing](screenshots/worktrees-missing.png) · [Repair](screenshots/worktrees-repair-review.png) · [101 members](screenshots/worktrees-many.png)

The [issue form](screenshots/worktrees-issue-fixture.png) and [PR form](screenshots/worktrees-pull-fixture.png) were captured from a temporary native build that passed synthetic issue and pull identities to the worktree manager. The checkout was real. These images do not demonstrate live provider authorization. The [recovery view](screenshots/worktrees-recovery.png) used a simulated pending record.

## [Local stacks](stacked-branches.md)

Use separate checkouts to develop members. Before applying a restack, switch all affected checkouts away manually. Flux inspects inactive members on demand.

## Hosted stacks

Linked checkouts share publication exclusion. Refresh after another checkout changes a member. Keep per-worktree edits local and select the intended provider identity in each session.
