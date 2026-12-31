# Stack synchronization

## Inspect, review, verify

Flux treats a stack as a sequence of independently authorized changes. A report is a point-in-time observation. The entire small chain is observed again at confirmation. No background push, fetch, PR creation, retarget, merge or automatic retry runs. Steps already verified remain in place if a later step fails.

The provider uses [matching refs](https://docs.github.com/en/rest/git/refs#list-matching-references) and exact full ref comparison. Prefix matches are not the requested branch. Missing permissions, malformed identities, oversized results or incomplete pages block progress. One inspection uses a repository lookup, one base query and at most one head and one PR query per member, plus account verification. This avoids listing the whole repository. Reads run sequentially with cancellation between requests. A blocking request can take until its timeout. The active panel retains one report and a review. There is no global mutable hosted snapshot or polling cache.

## Publishing one head

The provider resolves the selected user and exact verified repository again. The engine rechecks its Git snapshot, configuration, allowed destination and exact local head under the common writer lease. Only a committed same-name local head can be sent. There is no checkout switch, stage, stash, index rewrite or tracking configuration change. This works for an unselected local branch. Original checkout bytes stay local.

| Observation | Supported decision |
| --- | --- |
| Missing, never verified | Create only, with an empty expected ref value |
| Existing, equal | No push |
| Behind local with known ancestry | Fast-forward guarded by the observed remote ID |
| Diverged from the last recorded remote tip | Review a single exact replacement lease, only if the tracking ref agrees and one merge base exists |
| Remote ahead, unexpected replacement or stale tracking | Inspect and explicitly fetch or reconcile outside the step |
| Known remote member disappeared | Stop and investigate |

The isolated [push](https://git-scm.com/docs/git-push) passes the exact commit as source and one full refs/heads destination. An explicit force-with-lease pins the expected ID or absence. No implicit lease renewal, wildcards, mirror, custom push mapping, tags or refs/flux publication. Server protection remains effective. The engine updates tracking separately and [ls-remote](https://git-scm.com/docs/git-ls-remote) reads back the exact result. Multi-ref atomic push is not offered. Atomic Git transport would not make subsequent API changes atomic.

## Hosted review and parent merges

Create PRs bottom up after synchronizing branches. Each creation rechecks both refs and the provider comparison. Retargeting a linked open request sends only a base change. Inspect the old and proposed base, head and revision first. Diffs, comments, approvals and required checks can change. Reopen the shared browser to retrieve fresh review and check information. GitHub REST does not supply an expected-head transaction for base edits. A concurrent change can still occur between preflight and submission. A mismatched postflight requires investigation.

Merged state comes from an adopted PR's provider merge timestamp. A closed request, missing branch or matching tree is insufficient. The descendants stop. Fetch and verify the resulting base separately. A merge commit can preserve ancestry. Squash and rebase merges can change commit identities. Do not infer patch equivalence from messages or automatically drop changes. Use [local membership removal](stacked-branches.md) to retire only the merged member after review, preserving its branch and worktrees. Inspect the first remaining child's original boundary and [preview the suffix](restacking.md). Resolve supported conflicts privately. Confirm local publication and then inspect GitHub again. Review each lease or retarget separately. Missing boundaries and ambiguous ranges require manual intervention.

## Interruption

Before sending, persist the intended operation and IDs in the profile. Git sends additionally use the family push journal. API mutations additionally use the existing durable submission reservation. Read back the provider or transport state. A lost response, cancellation after send or failed verification can leave a pending record. Reopening the same stack with the same account rebuilds the plan. **Reconcile observation** requires a matching observed effect and explicit review. It never resends the original operation. A matching PR after a lost response is evidence of the desired relationship, not proof of who created it. Check its content before accepting. Mixed or absent evidence, deleted members and inconsistent journals can require manual investigation. Do not delete markers to retry.

A profile stores one pending intent and up to 128 completed mutation steps per account/repository/stack, with a 1 MiB combined bound including saved drafts. No automatic expiry. Continuation recalculates remaining actions from current data. There is no persisted unattended queue, distributed lock or all-or-nothing rollback. See [recovery](recovery.md).

[Publication](screenshots/hosted-publish.png) · [Lease](screenshots/hosted-force.png) · [Merged parent](screenshots/hosted-merge.png) · [Uncertain result](screenshots/hosted-uncertain.png). Provider data is simulated.
