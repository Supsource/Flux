# Remote operations

Press **F4** in a repository or choose **Repository remotes** in Settings. The toolbar opens the same review surface. Cmd/Ctrl+Shift+P finds remote commands. Tab and Shift+Tab move between controls. Esc closes a review. Closing a review starts no operation. Use the progress control or **Cancel remote operation** to request cancellation after starting a job.

## Reading the toolbar

The toolbar compares the local HEAD with the locally recorded tracking tip. ↑ counts commits reachable only from HEAD. ↓ counts commits reachable only from the tracking tip. A nonzero value on both sides indicates divergence. These numbers say nothing about changes on the server since the last fetch. Session fetch timestamps cover successful individual fetches and pulls. Local refresh makes no network request.

Unborn, detached, untracked and missing tracking states are separate. Missing means that Flux has no usable local tracking ref. The branch could be unfetched, pruned or no longer advertised. Shallow, incomplete or unsupported histories may have unknown counts. A server can hide refs. Never infer deletion from a missing advertisement.

## Configuration and tracking

1. **Add remote** accepts a simple unique name and credential-free HTTPS, SSH, user@host:path, a trusted absolute bare directory or a local file URL. A bare path gives Git access to another local repository. Use only a repository you trust. No connection is attempted by adding it.
2. **Edit URLs** can set a separate push destination. Leaving it empty uses the fetch destination. Each operation shows the destination and allows copying the approved URL. Multiple URLs, custom mappings, mirrors and unsupported keys are visible as restricted configurations. Repair these with a trusted external Git client. Blocked URLs are withheld.
3. **Rename remote** changes the local config section and its standard fetch mapping. **Remove remote** removes that config section. Both preserve remote repositories, server branches, existing tracking refs and branch upstream names. Fetch the new name and set tracking separately. An abandoned tracking namespace can prevent reusing a name. Flux never silently repurposes it. Flux moves or clears matching account hints after successful changes.
4. **Set upstream** writes the current branch’s remote and full merge ref, even when the remote branch has yet to be fetched. Select the remote and type the branch without the refs/heads/ prefix. No branch is created by this action.
5. **Verify push destination** uses [ls-remote](https://git-scm.com/docs/git-ls-remote) for exactly the selected branch at the push URL. It reports the advertised object ID or absence. This read cannot prove write authorization.

The supported mapping is `+refs/heads/*:refs/remotes/<name>/*`. Names use ASCII letters, digits, dots, underscores and hyphens with additional ref-safety restrictions. Branches may include slash-separated components. The panel shows any recognized branch or remote push default. Operations always use explicit selections. A push default never authorizes a transfer.

## Transfer choices

| Action | Effect |
|---|---|
| Fetch | Import branches into the selected tracking namespace. Review new, advanced, rewritten and pruned counts. The local branch, index, worktree, drafts and FETCH_HEAD remain alone. |
| Fetch all | Explicitly visit the displayed list sequentially without Flux account credentials. Standard SSH policy still applies. Stop on first failure and report how many completed. No pruning or tags. Use individual fetch for account selection. |
| Include new tags | Import absent tags. A conflicting tag stops publication. Existing tags are never forced or pruned. |
| Prune | Explicitly delete direct tracking refs missing from this advertisement only in the selected namespace. Hidden refs can also be absent. Check access before pruning. |
| Pull | Fetch the configured remote, then attempt a clean fast-forward to the newly advertised upstream commit. |
| Push | Send only the current committed tip to a selected branch. Git enforces normal non-fast-forward checks. An absent target can be created. No automatic staging, tags, hooks, commits or force fallback. |
| Publish branch | For an attached committed branch without upstream, require an absent remote target using an empty expected value. Optionally set tracking after Git confirms success. A distinct push URL requires separate tracking setup. |
| Force with lease | Review both full commit IDs and the destination. Confirm the destructive action explicitly. Only the exact reviewed old ID can be replaced. Fetch again and start a new review after rejection. |

The initial account choice is anonymous. Where supported, the GitHub picker marks the preferred account using remote, repository and default precedence. Select a specific account to use it. Switching accounts never changes commit authors. See [authentication](authentication.md) and [transport policy](security/remote-operations.md).

## Engine contract

`flux_git::remote` is implemented under mutation/remote so it can share the writer lease, validation, config lock, index policy and subprocess backend. It has no GPUI dependency.

- `State::inspect` consumes a full shared snapshot. `inspect_cached` accepts a previous state and can reuse known counts for the same repository, HEAD, upstream and tracking object. Gitoxide supplies locations, HEAD, refs, metadata, operation state and snapshots. Standard Git 2.39+ supplies effective config, [rev-list](https://git-scm.com/docs/git-rev-list) symmetric-difference counts, transport and checkout. The pinned Gitoxide feature set lacks the complete transport and checkout policy needed here. No additional transport framework is required.
- `State::edit` accepts typed Add, Urls, Rename, Remove and Track edits. A temporary copy is edited with git config under a separately owned config.lock. Check location, configuration digest, lock identity, HEAD, refs and index again before replacement. The config and Flux registry have separate durability boundaries.
- `credential_destination` validates the reviewed account endpoint before credential resolution. `State::execute` accepts a name, branch, typed Operation, optional single-use credential, cancellation token and stage callback. It checks again under the shared common-directory lease. Consumers receive an Outcome or Issue. Never convert a failed ordinary push to a leased update.
- [Fetch](https://git-scm.com/docs/git-fetch) runs in a fresh private bare directory with explicit branch and optional tag mappings. Git reads and writes the local object database. The engine compares incoming refs with the review and submits a single old-value-checked [update-ref](https://git-scm.com/docs/git-update-ref) transaction using no-deref. Unreachable objects may remain on failure. There is no automatic garbage collection, submodule recursion or LFS transfer.
- [Push](https://git-scm.com/docs/git-push) uses porcelain status and one object-ID-to-branch refspec in the isolated directory. A lease includes both destination and full expected commit. The actual server validates it. Successful writes update local tracking by compare-and-swap only when fetch and push destinations agree.
- Pull refuses local changes, ignored and untracked paths, unusual index flags, missing history, active operations and unsupported hooks or conversions. Both trees must use supported ordinary files. Symlinks, gitlinks, .gitmodules and .gitattributes block integration. Git owns checkout, index and ref locking through [merge --ff-only](https://git-scm.com/docs/git-merge) with overwrite-ignore and autostash disabled. No merge commit, rebase, stash or conflict resolution is offered. A fresh snapshot checks the expected tip, branch and clean status.

## Cancellation and recovery

The desktop schedules at most three jobs and one per library entry. Common-directory leases exclude overlapping Flux mutations across linked worktrees. Switch tabs freely. Close and normal quit wait for outstanding work. Completion reports include repository and action. Active shared state receives a full refresh. Parked entries revalidate on activation. Progress is phase-based with no invented percentages.

Cancellation is cooperative during authentication and supervised transfer. Ref publication and checkout run under separate bounded non-cancellable policies once begun. A killed client cannot roll back remote state. A failed pull can leave fetched refs in place. An interrupted checkout can affect files and index. Inspect the repository before repair. If push succeeded but local tracking failed, fetch and configure tracking separately.

### Persistent verification

Before desktop push, publish or leased replacement, Flux creates a private verify-v1 record under the active profile. A SHA-256 digest of the canonical common directory keys it across linked worktrees. The record stores hashed worktree and literal destination, remote name, target branch, intended commit, operation, timestamp and expected ID for an explicit lease. Publication expects absence. No URL, credential, draft or Git output is stored. Record presence means verification required. Confirmed completion or definite failure clears it. The write-ahead design can conservatively request verification after a crash before transmission.

A profile publication lock covers verification, configuration changes and the gap before Git writer acquisition. The durable record is created exclusively. Failed or unreadable storage blocks a replacement publication. Another library entry for the same repository cannot bypass it. This policy belongs to the desktop request layer. Direct library consumers must provide their own persistence.

After an uncertain result or interrupted process, open F4, choose the original push destination and **Verify push destination** for the recorded branch. Successful inspection of that exact endpoint and target clears the record, including an empty advertisement. Compare the result against the intended commit before deciding whether another operation is appropriate. Hidden refs or subsequent updates can affect the result. Verification cannot prove which client performed an update. No automatic retry occurs.

Keep the same profile and common directory. Moving the repository, restoring a profile backup, editing config externally or deleting profile files can disconnect the record from its target. Restore the original destination if necessary and verify independently with trusted Git before attempting repair. Storage failure after a successful transfer can leave a pending warning. Git, the server and profile files do not participate in one atomic transaction.

## Native captures

[Toolbar and divergence](screenshots/remote-diverged.png) · [Settings](screenshots/remote-summary.png) · [Upstream](screenshots/remote-tracking.png) · [Anonymous HTTPS](screenshots/remote-public.png) · [Public fetch result](screenshots/remote-public-result.png) · [Progress](screenshots/remote-progress.png) · [Behind](screenshots/remote-behind.png) · [Pull](screenshots/remote-pull.png) · [Publish](screenshots/remote-publish.png) · [Push](screenshots/remote-push.png) · [Rejection](screenshots/remote-rejected.png) · [Lease](screenshots/remote-lease.png)

Captures used temporary local repositories and a native macOS QA driver. The public fetch was read-only. All server writes targeted disposable local bare fixtures.

## Interactive rebase

Rebase changes local history only. Refresh remote state before considering publication. Preserve explicit branch selection, verification and exact leases. Never infer permission to force push. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## GitHub platform

[Creating a repository on GitHub](github-publication.md) leaves Git configuration untouched. Review remote addition, branch publication and upstream tracking separately. Verify the actual push destination even if the fetch URL has a saved hosting identity.

## Pull request integration

Use F4 for reviewed branch publication before creating a pull request and for explicit synchronization after [merge](pull-request-merging.md). No pull action calls a local transfer.

## Hosted delivery

The Git transport does not handle Actions, releases or asset HTTP transfers. Hosted review receipts remain separate from publication verification.

## Linked worktrees

Local worktree creation from a remote-tracking tip does not fetch, configure tracking or publish. Shared remote configuration and remote-tracking refs can change in a sibling. Check the active checkout and destination before any transfer. Existing publication receipts still apply. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

An upstream or locally reachable shared tip is a warning only. The existing explicit remote verification and lease requirements still apply. Stack previews and writes never contact a server.

## Hosted stacks

[Member publication](stack-synchronization.md) uses the observed value or explicit absence for one same-name branch. No multi-head push, implicit fetch or automatic retry.
