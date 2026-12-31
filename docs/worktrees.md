# Worktrees

Open a checkout and select **Worktrees** or press **Shift F11**. Git lists the main entry first even when a linked checkout is active. The selected row and the active badge have different meanings. **Inspect** reads that checkout's current status, including ignored paths and operation state. **Scan status** samples the first 24 filtered entries sequentially. Counts are Git status summaries, not an inventory of all disk contents. A clean status can still hide ignored content. Refresh after external changes. Use **F11**, type a path, branch or commit prefix, then use arrows and Enter to open a checkout. Escape cancels inspection.

## Identity and discovery

The canonical common Git directory identifies a family for its current location. The canonical per-worktree Git directory is the engine Identity. The root locates files and can change on move. These paths are local identities. A replacement at the same path or an external relocation of the entire family is not a globally unique identity. Do not infer a relationship from a label, remote or commit ID.

On a worker, call flux_git::worktrees::Family::discover with an active snapshot and cancellation token. The existing backend runs Git 2.39 or later with local configuration, supervised output and no interactive prompts. Git's NUL-delimited porcelain list supplies membership, locks and prunable reasons, including entries that cannot be opened. The catalog stops at 4,096 members or the subprocess output limit. Paths use native Unix bytes. Non-UTF-8 branch names and unfamiliar fields fail closed. Display strings escape controls and may replace undecodable bytes. Profile write intents require JSON-representable paths.

Member rows are hints. Family::inspect reopens the actual root with Gitoxide, checks common directory, linked administrative path and backlink, branch and object, then requests summary status. A missing, inaccessible or changed checkout cannot authorize writes. Bare sources, unusual layouts and unborn histories have limited inspection support. Use an ordinary committed checkout for management.

## Local changes to the family

- **Register** adds an inspected member to the library. **Open** also activates it. Existing IDs, aliases and groups survive a verified move. Closing a tab and removing a library entry never delete a checkout.
- **New worktree** offers a new local branch at HEAD, an available local branch by name or a detached HEAD. Choose **New worktree from tip** in Branches for a local or remote-tracking tip. History offers **New worktree here** on a selected commit. The commit is pinned, even if a label later moves. No implicit fetch, upstream setup or publication occurs.
- The proposed directory is a sibling with a topic, issue or PR suffix. Edit it before review. Its basename becomes the initial display name. Use Rename for a library alias. Open after creation is an opt-in profile preference. Choose an absent absolute path with an existing canonical owned parent outside any repository. Existing directories, symlinks, overlapping paths, nested repositories and control characters are rejected. Do not use shared writable parents.
- Lock and unlock are separately reviewed. A Git worktree lock protects against administrative changes, not edits to files. A locked or missing removable drive is never automatically pruned.
- Move uses Git's normal move operation. Select a closed, inactive, clean linked branch and an absent destination on the same filesystem. No recursive copy fallback exists.
- If an unlocked linked checkout was moved externally, open the main checkout, select its stale row and choose **Repair**. Supply the actual existing path. Flux requires the old path to be absent, the moved checkout to point to the corresponding administrative directory and the backlink to name the old root. All other linked entries must validate. Review the administrative link, then Git performs repair and Flux checks the new catalog. A moved main repository, several broken links, ambiguous or missing metadata and missing drives require manual investigation. No prune command is provided.
- **Remove** deletes the reviewed directory and checkout metadata using ordinary Git removal. The branch stays. No automatic undo or force exists. Never use this to dispose of unreviewed work. Close the target tab first. Main, active, locked, detached, conflicted, dirty and unsupported checkouts are excluded. Resolve saved commit drafts and pending recovery work first. Because older checkpoint names are opaque, any saved merge or rewrite checkpoint in the profile can block relocation or removal.

## Review, safety and recovery

Intent describes Add, Move, Repair, Lock, Unlock or Remove. Family::prepare creates a Review. Family::apply takes the shared family lease, repeats preparation, compares the exact review, runs Git and checks the resulting membership. Removal additionally verifies the branch tip, absent root and absent administrative directory. No cleanup runs on failure. Gitoxide provides status and blob hashing. Git owns checkout semantics and administrative writes. Commands pass arguments directly, disable hooks and network protocols, and reject unsupported filter, sparse, partial-clone, hook and per-worktree configuration. No setup tasks run. No files are copied from the active checkout. Tracked files in the requested commit are checked out normally.

The supported write subset targets ordinary SHA-1 repositories. Creation, move and removal reject trees with gitlinks, symlinks or more than 20,000 files. Before move or removal Flux walks the directory, rejects additional files and directories including empty and ignored ones, and checks regular files against committed blob IDs. Limits are 16 MiB per file and 256 MiB total for this verification. Conversion differences can block a clean-looking checkout. Unsupported administrative entries, recovery refs, active operations and locks can also block the request. A closed, quiet checkout is required. Git and Flux cannot atomically exclude concurrent filesystem editors between the final check and Git's operation. File metadata such as extended attributes is not backed up.

The desktop reserves an exclusive profile record per common directory before execution. A known preflight failure or verified success retires the exact record. Post-dispatch errors, cancellation, interruption or failed verification can leave partial changes including a branch without a checkout. Reopen the manager, check both displayed paths, branch tip, Git membership and actual files, then acknowledge only after investigation. Acknowledgement checks the catalog again and clears the matching receipt only. It cannot repair files, prove absence of side effects or replay a request. Register an existing checkout if the library update was interrupted. Registry saves, issue associations and Git are separate transactions. Earlier remote publication and operation records retain their own reconciliation procedures.

See [parallel development](parallel-development.md), [Git worktree documentation](https://git-scm.com/docs/git-worktree) and [benchmarks](benchmarks.md).

## [Local stacks](stacked-branches.md)

A member opens the worktree panel with branch context. Occupied branches can be inspected and previewed. Rewriting them is blocked even for clean checkouts.

## Hosted stacks

A member can be published from another checkout of the same family without switching it. Inspect committed tips independently of worktree drafts. The selected checkout is pinned for confirmation.
