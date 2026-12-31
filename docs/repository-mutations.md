# Local repository writes

## API and lifetime

`flux_git::mutation` has synchronous entry points for workers. Pass a full `Arc<Snapshot>` and a cooperative `Cancel`. Prepare `Files` with native paths and Direction, `Partial` with a displayed ComparisonResult and source coordinates or `Restoration` with the recovery directory. Read `CommitInfo` before constructing a `CommitPlan`. Keep the plan for confirmation. Consuming execute returns a Receipt with repository identity, wall times, previous tip, typed Effect or Failure, cancellation flag and optional Undo. Preparation errors have no receipt. `configure` accepts a checked Person. See [staging](staging.md) and [commits](commits.md).

The desktop schedules preparation and publication separately on GPUI workers. It associates progress with the Git directory, checks the view generation on preparation and refreshes the active repository after publication. Switching tabs suspends the view. Background outcomes use the repository name when another tab is active. Quit waits for pending work to finish or safely cancel. Receipts are in memory. There is no persistent general transaction log.

## Preconditions and publication

1. Reopen via the inspection engine with its ownership and discovery checks. Require the same location, HEAD (including symbolic branch), complete status and SHA-256 fingerprint of index bytes. Reject unmerged paths and detected in-progress operations. The reader fingerprints both sides of the status scan. Recheck the relevant working bytes, modes, message policy or expected ref as appropriate.
2. Acquire a process-local lease on the common directory and exclusively create the worktree's `index.lock`. Competing requests fail busy. Recheck under lock. Locks on other worktrees are independent across processes. On Unix cleanup checks device and inode. Creation-time comparison on other systems is weaker. Never break an existing lock.
3. Use Gitoxide for repository inspection, index and tree lookup, and writing blobs. Git 2.39+ runs with explicit repository paths and a private index copy. [update-index](https://git-scm.com/docs/git-update-index) accepts NUL-delimited entries without shell interpolation. Compare all resulting path, mode, stage and object ID rows against expected changes. Sync the lock, rename it over the index and verify its digest. The batch has one publication point. This does not compare every optional index extension.
4. Commit creation uses [write-tree](https://git-scm.com/docs/git-write-tree) and [commit-tree](https://git-scm.com/docs/git-commit-tree). [update-ref](https://git-scm.com/docs/git-update-ref) prepares a transaction with the expected old ID. Check HEAD's target again before committing, then verify the tip. Identity updates use a separate config.lock and byte comparison. These Git interfaces provide interoperability with existing Git indexes and reflogs. Flux never invokes an arbitrary repository command.
5. Cancellation is cooperative before publication. During a blocking Git process or filesystem call it may be delayed. A late request can accompany a successful effect. Failed preparation or ref updates can leave unreachable objects. A failed post-write check can mean Unknown or Partial. Refresh and inspect status, index, HEAD, reflog and any recovery file before retrying. Never blindly roll back over a newer edit.

## Trust and limits

Git reads local, global and system configuration including includes. The child environment is restricted. Prompts, external hooks, fsmonitor, transport protocols, automatic maintenance and replacement objects are disabled for plumbing. Commit policy is checked separately before writing. No user scripts, signing helpers or content filters are intentionally run. See [attributes](https://git-scm.com/docs/gitattributes). Use maintained Git and trusted local configuration. Ownership checks cannot defend against a hostile same-user process, malicious filesystem or compromised Git executable.

Checks and locks coordinate cooperating writers. There is no single atomic transaction across disk, objects, refs, config and index. Editors can race the last check. Crash durability is filesystem dependent. A crash may leave locks or temporary files. See [supervisor budgets](process-supervision.md). Mutations check the raw index for sparse and split extensions before publication. The input index budget is 64 MiB. The private copy must match the reviewed digest. An index candidate is synced before the final checks. Config writes from the composer pin the reviewed local config fingerprint. Reference publication rechecks HEAD, snapshot and index lock while the ref transaction is prepared. See the [compatibility matrix](compatibility.md) for excluded formats and policies. Shared-group permissions and path aliases remain limitations. Private replacement files can change metadata such as group permissions. The SHA-256 fingerprints use RustCrypto sha2 (MIT OR Apache-2.0) for consistency checks, independent of Git object format.

## Recovery boundary

On macOS and Linux use a supported local filesystem with no-replace and exchange rename semantics. Flux checks native path components and uses directory-relative no-follow operations. Restoration is limited to a single tracked regular text file or its deletion. Hardlinks, special modes, symlinks, conversion-dependent content and oversized files are excluded.

Before replacement, Flux writes and syncs a private checksummed record under the application data directory `recovery-v1`. Each worktree has one slot keyed by root and Git directory. The directory admits eight slots, with no silent eviction. A new restore can supersede that worktree's previous backup even if publication then fails. Records contain plaintext path, prior bytes or absence, permissions, expected result digest and index stamp. Protect them like source code. No automatic expiry. A successful recovery consumes the record. If full, archive or remove obsolete records manually only after inspecting the need for recovery.

Recovery checks ownership, private permissions, link count, checksum, tracked entry, index and current bytes before replacing anything. A damaged prior record blocks replacement. The parent directory identity and index lock are checked before exchange. Consumption rechecks record bytes before deletion. If an exchange displaces unexpected data, inspect the adjacent hidden `.flux-` file and the recovery slot. File contents and ordinary permissions are the scope of recovery. Extended attributes, ownership, ACLs, timestamps and concurrent editor writes are outside it. Windows restoration and partial discard are unavailable.

## Transfers and local integration

[Remote jobs](remote-operations.md) share the common-directory lease with index and commit operations. Fetch can retain objects after cancellation. It publishes only selected tracking refs and optional new tags. Pull checks the current index and working tree again after fetching, then delegates actual checkout locking to Git. It never implicitly restores files. A failed integration may follow successful fetch. A confirmed server update may precede failure of the local tracking transaction. Preserve these partial outcomes.

## Branch mutations

[Branch edits](branches.md) share writer exclusion. Create and safe delete use prepared Git transactions. Switch, rename and [local merge](merging.md) use supervised Git with a final state check. A successful create may precede a failed checkout. The profile retains limited commit hints for branch creation. It provides no blanket undo. Remote uncertainty uses [durable verification](remote-operations.md#persistent-verification).

## [Commit history](history.md)

Historical selection, comparison and tree browsing do not require checkout. The only new mutation is [local tag management](tags.md). Reuse the prepared ref transaction and expected raw object ID. Never infer permission to delete a remote tag or replace an existing tag.

## [Advanced local operations](advanced-operations.md)

Advanced writes establish a pending Git anchor before checkout or ref movement. Cancellation becomes advisory across this boundary. See [retention and interruption handling](recovery.md). This does not change earlier single-file restore storage.

## Conflict workflows

Document::publish uses the writer lease and index lock. Treat partial SaveAndStage as a possible disk change even if staging failed. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

A rebase pause has no public changes. Only an unpaused Preview can execute under the common lease with a protected old tip, real index lock and prepared HEAD transaction. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Linked worktrees

Worktree apply takes the common-directory writer lease and repeats preflight. The desktop creates an exclusive worktree intent before execution. A post-dispatch error is uncertain until inspected. This journal is independent of index undo and remote reconciliation. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stack publication uses the family lease and prepared ref protocol with an 8192-byte input bound. [Recovery](recovery.md) explains why objects and anchors can survive failed transactions.

## Hosted stacks

Local restack confirmation grants no remote authority. Each [hosted step](stack-synchronization.md) requires fresh inspection and separate review. Archiving a completed local receipt leaves refs intact.
