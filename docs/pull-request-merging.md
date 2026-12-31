# Hosted merge and recovery

Review the current pull overview, Reviews, Checks and Statuses, then open GitHub to confirm any policy or queue requirements. Reviews show provider review events. Checks shows individual check runs on the exact head and Statuses lists commit statuses. These paged results do not aggregate required checks, determine approval sufficiency or enumerate all repository rules. Missing permissions, absent checks and unknown mergeability never establish readiness.

## Supported operation

Flux offers only a merge commit with GitHub's default title and message. It requires a verified account and repository, allowed merge commits, reported user push access without admin, an enabled non-archived repository, an open non-draft unmerged pull and explicit positive mergeability with a clean provider state. This conservative gate can hide legitimate options. It cannot predict branch policy or detect every queue requirement.

Confirm the repository, number, branches, base and reviewed head. The worker rereads the pull, repeats the checks and sends the [REST merge request](https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request) with the exact head SHA and fixed method. GitHub enforces rules. There is no force, administrator override, fallback strategy or automatic retry. The head precondition does not lock the base. Squash, rebase, auto-merge, branch deletion and queue management remain unsupported. Use Open on GitHub for required queues or uncertain states. A queued pull is not proof of a merge.

Success requires a positive response followed by the same pull and head with a merge timestamp and matching merge SHA. No local branch changes follow. Use F4 separately for [fetch and synchronization](remote-operations.md).

## Submission records

Hosted writes reserve a synced, no-clobber marker before sending. The profile namespace includes the configured client identity. A digest of the reviewed target, operation, path and payload distinguishes attempts. The record stores operation category, timestamp, numeric account and repository, available revision information and returned object ID where supplied. Raw review text stays out of receipts. Hashes are sensitive metadata and provide no encryption.

Definitive denial, rejection and rate limiting release the reservation. Cancellation after submission, failed verification and lost responses may leave durable markers. Even a completed request keeps its marker. Identical requests cannot be blindly sent again. This conservative policy can also block legitimate repeats. A changed message, path or revision is a different fingerprint. A request in a separate profile is not protected by these records.

After interruption reload the pull explicitly. Inspect the provider's conversation, reviews, head, merge state and actual commit on GitHub. A merge by someone else cannot prove that your request succeeded. Do not retry based on a local timeout, missing item on one page or incomplete access. There is no automatic cross-profile reconciliation, unresolved receipt clearance or rollback. Preserve evidence if identity cannot be established.

See simulated [merge review](screenshots/pr-merge.png) and [uncertain submission](screenshots/pr-pending.png).

## Checks and runs

A successful workflow is insufficient to prove merge permission. Refresh the pull and apply the existing head and server checks.

## Hosted stacks

A merged parent stops descendant publication. Fetch separately, inspect ancestry and review [retirement and reconciliation](stack-synchronization.md). There is no cascading merge.
