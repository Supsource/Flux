# Restacking safely

Consider main → model → api. A contributor amends model. The new model tip is the destination. The old model tip still recorded for api is the exclusive start of api's commit range. Recomputing a fork from the new tips alone could transplant the original model work twice.

## Planning

Choose the whole stack, a selected suffix, a replacement local base or an adjacent swap. A Draft pins all input refs, the checkout and the committer timestamp. Preview rechecks the catalog and profile, then walks the actual first-parent edges back to each stored boundary. A rewritten member that has lost its own recorded tip must be investigated. Start below that member if the child's original boundary is intact. An advanced destination containing the first replay commit, a repeated source object, a missing object, a merge, a signed source or an empty replay result can block execution. Content-equivalent patches with different IDs cannot generally be identified automatically.

A separate boundary operation **Move first commit to parent** requires an aligned, unchanged linear stack and at least two commits on the selected noninitial member. The preview identifies the exact commit as the proposed preceding branch tip. Only that branch advances. The child keeps its tip and records the new exclusive start. No commit is copied or dropped. Arbitrary commit movement and combining multiple independent rewrites are unsupported.

## Private preparation

The shared rebase sandbox uses an isolated index and temporary object store with original objects available for reading. For each original change the three inputs are its parent tree, the prepared destination tree and the source tree. Flux reconstructs commits in order with the shared author, message and committer handling. A Plan contains the before and proposed chains, tip changes, commit mapping and local sharing hints. A paused plan is incomplete and cannot be published. Replay checks at most 16 linear source commits total across the selected suffix, including unchanged ranges. The existing Git policy, identity, hook, conversion, output and timeout checks still apply. SHA-1 and supported local configurations only.

For a single regular 100644 text conflict per step the [merge editor](merge-editor.md) presents new parent, original and incoming content. Choose a side, take both or edit manually. Remove markers and continue to recalculate. Unsupported modes, multiple conflicted paths at one step, binary data, more than 128 regions and unsupported text stop preparation. There is no live Git sequencer to abort.

**Save checkpoint** explicitly stores the draft, inputs, prior answers and current manual text in plaintext in the profile. The manual draft limit is 512 KiB. One checkpoint per family blocks competing stack edits. Resume in the originating checkout. Answers bind to source, destination tree and unmerged stage data. Temporary objects are rebuilt. Stale inputs can prevent resumption. Discard removes the checkpoint only. Closing without saving loses unsaved text. Use the same precautions as for source files.

## Review and application

The preview checks local remote-tracking reachability and upstream divergence for changed tips. Remote data can be stale or absent. Publication may be unknown even when there is no upstream. Coordinate shared rewrites separately. There is no network verification, push or implicit force operation here.

Switch away from **every** branch whose ref would change, including clean linked checkouts. The writer rediscovers the family and inspects operations before publication and again after transaction preparation. Locked, unavailable, prunable, bare or busy family members can block the entire write. The publication scan accepts at most 32 checkouts. Flux never resets a checkout or edits its index to make a plan eligible. Independent external processes can still race the final occupancy check. Avoid concurrent checkout or worktree changes.

A metadata-only plan saves the reviewed chain without a ref update. Other plans revalidate the private result, persist a pending record and protect every original tip before materializing objects. [Git update-ref](https://git-scm.com/docs/git-update-ref) provides expected-value updates and verification of unchanged inputs and protection refs in one prepared transaction. A multi-ref transaction does not give concurrent readers snapshot isolation. See [recovery](recovery.md) for separate filesystem and profile boundaries.

Native examples show [replay](screenshots/stacks-resume.png), [reordering and checkout restriction](screenshots/stacks-swap.png), [conflict](screenshots/stacks-paused.png), [checkpoint](screenshots/stacks-checkpoint.png) and [recovery](screenshots/stacks-recovery.png). Labels and spacing may vary between development builds.

## Hosted stacks

After a rewrite inspect [each hosted tip](stack-synchronization.md) again. An unchanged PR number cannot authorize replacement. Recheck descendant boundaries before previewing a suffix after a parent merge.
