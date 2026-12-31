# Manual bisect

Open History with **F3**, select a known good revision and press **G**. The other boundary defaults to HEAD. Alternatively pin good and select bad. Edit either boundary and check the pair again. Review both IDs and subjects before **S** to start. Use **Enter** to confirm a requested decision and **Escape** to cancel. No tests, scripts or checkouts run automatically.

- **Enter** outside confirmation opens the investigation target in the graph. Inspect it before deciding. Return through **G** in History.
- **C** requests a detached checkout for local testing. Review the actual checkout before classifying. After a detached test, check out the next candidate before marking it.
- **G** means the problem is absent. **B** means it is present. **K** skips an untestable candidate. Inspection alone is sufficient only if you can actually determine the result.
- **X** ends or abandons the session and requests restoration if needed. Confirm explicitly. Closing the window leaves the session on disk.

## Model

The history Catalog resolves boundary names to immutable commits in bisect_plan. Start on an attached local branch in a supported SHA-1 repository with complete history, no grafts or conflicting Git operation. Good must be a strict ancestor of bad. A useful result assumes a consistent property along ancestry. Reverts or independent introductions can invalidate this assumption.

[Git rev-list](https://git-scm.com/docs/git-rev-list) ranks the current bad ancestry excluding all known good ancestors with --bisect-all. The first eligible ranked commit is offered. Bad narrows the tip. Skip excludes only the test, leaving the commit possible. The last known bad alone identifies a unique result. Remaining skipped alternatives mean ambiguity. This follows Git reachability including merge parents. Tie and skip ordering can differ from [git bisect](https://git-scm.com/docs/git-bisect) and its [candidate selection](https://github.com/git/git/blob/master/bisect.c). Limits include 50,000 remaining IDs and 256 marks.

## Durability and safety

Catalog::bisect_decide takes the reviewed Session and a typed Decision (Start, Mark, Checkout or End). It leases the repository, rechecks the saved state, original ref, HEAD and ranking, and persists accepted steps in the local profile under bisect-v1. Worktree keys separate linked checkouts. Inspection-only sessions do not move HEAD. Checkout uses the existing guarded switch with clean-state, conversion, hook and collision checks. Keep untracked and ignored material safe outside the test checkout. Never clean a failed test automatically.

Before moving, Flux protects the original tip with a recovery ref and records the intended transition. After restart reopen the same worktree and profile and press **F3**, **G**. Catalog::bisect_resume reconciles expected endpoints and recomputes candidates. There is no unattended restart or rollback. The original branch must still point to the saved tip. End returns to that branch after checkout and retains recovery evidence. The backup covers committed history only.

If blocked, preserve the profile, recovery refs and new files. Inspect status, HEAD, branch tips, linked worktrees and reflog independently. Resolve dirty or conflicting state explicitly before reopening. Unexpected endpoints or partial filesystem changes may require manual recovery. Profile replacement and Git changes cannot form one atomic transaction. Avoid concurrent branch changes and other Flux writes during a session. A profile session does not impose a global freeze.

Catalog::external_bisect inspects Git's own bisect state including no-checkout sessions. Flux does not adopt it or write native bisect metadata. Finish it with the initiating tool. Never use git bisect reset to clear a Flux checkpoint.

## Linked worktrees

Classification is bound to the candidate and the original checkout. A sibling at the same commit is not a substitute for the running session. Worktree administration checks for active bisect state. See [worktree lifecycle and limits](worktrees.md).
