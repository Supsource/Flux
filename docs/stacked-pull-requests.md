# Stacked pull requests

## Start locally

Create a [local stack](stacked-branches.md) using ordinary local branches. For example, declare model above main, api above model and tests above api. In **F1 → GitHub stack** (H), the initial panel shows just these local dependencies. No account, network request or remote mutation is required to use the stack. Up and down select members after inspection. Enter opens the available review from the panel focus. Tab reaches the individual actions. Escape closes the panel.

## Connect explicitly

1. Follow [GitHub App setup](github-app-setup.md) and connect the intended user. In Accounts verify the local remote and use **Save hosting identity**. The association in the library is a routing hint.
2. Open GitHub stack and choose the remote, account ID and repository ID to inspect. Flux checks the canonical GitHub HTTPS destination, revalidates the numeric user and checks the repository name and numeric ID. Fetch and push endpoints must agree. No silent primary-account fallback. The panel never requests a credential for a response URL.
3. Read the plan. **Link member** explicitly records the same-name mapping in the profile. **Adopt pull request** is a separate review. Discovery uses a head-owner filter and validates the full branch, source, target repository and pull identity. Ambiguity and forks block adoption. Unlinked discovery covers open requests. A previously adopted number is looked up directly, including after closure.
4. Confirm one step at a time. Reopen and recheck between steps. A verified branch does not imply a PR, and a PR does not imply approved or passing checks. See [synchronization](stack-synchronization.md).
5. After the parent PR has been linked and its endpoints match, review the child PR. The first PR targets the external base. Each other PR targets the preceding branch. Mapping and base are derived from the declared chain, not editable revision expressions.

## Composition and review

Compose a title and Markdown body per member. The initial title is the branch name. Draft is the default. **Save draft** explicitly persists local plaintext under the account and member identity. Save before leaving. Changed parent or head IDs block silent attachment of older text. Copy stale text for manual review. Draft migration and deletion tooling remain limited. Existing GitHub titles and descriptions are never rewritten by stack synchronization. Flux does not insert navigation blocks, issue-closing directives or AI text.

Compare parent uses the local committed diff. The hosted member can open Files, reviews and checks through the existing [PR browser](pull-requests.md). It requests the exact inspected revision and subsequently uses the shared [review safeguards](code-review.md). Checks are scoped to the head commit. Read earlier reviews in their original context. There is no aggregate approval inference, stack-wide check rollup or automatic review submission. A linked local issue number is shown only for the matching account and repository.

## Implementation

The worker-facing API is flux_auth::pulls::stacks. Target::inspect returns a Report with Rows. Report::review produces a sealed Review for the selected step. Target::confirm repeats discovery and checks equality, including the checkout, family, account, provider repository, endpoint fingerprint and local profile. A successful confirmation invalidates the desktop view. Reinspect to derive remaining work. Report::save_composition uses the family lock independently of credential refresh.

The provider layer reuses the typed GitHub session, limited HTTP client, vault and reservations. It depends on flux-core for shared publication locking and persistence. The GPUI controller in crates/flux/src/stacks/hosted.rs owns presentation and cancellation. flux-git keeps the branch topology provider-independent. No new third-party library or service is required.

The versioned account-specific file is keyed by the registration/profile namespace, common directory digest, account, repository and stack ID. Each member retains its stable local ID, head name, intended base at linking, last recorded remote tip and any adopted revision. Names alone never imply adoption. A remote rename, repository relocation, new stack ID or split requires explicit review. There is no cross-account migration. Stored metadata and composition text are private local data. Credentials stay out of that file.

## Supported boundaries

GitHub.com, standard HTTPS, existing local and hosted base, same-name heads and same-repository linear stacks only. Up to 16 members per local stack. No cross-fork creation, arbitrary destination mapping, stack-wide merge, merge queue automation, live polling or automatic remote rollback. Observations can become stale immediately. A provider rejection is authoritative.

The design uses focused per-branch reviews as in [GitButler](https://docs.gitbutler.com/features/branch-management/stacked-branches), explicit dependency order as in [Graphite](https://graphite.com/docs/command-reference), and separate draft and submission decisions as in [GitHub CLI](https://cli.github.com/manual/gh_pr_create). It does not require a special remote branch format.

## Native evidence

[Offline plan](screenshots/hosted-plan.png) · [Dark](screenshots/hosted-dark.png) · [Light](screenshots/hosted-light.png) · [Adoption](screenshots/hosted-adoption.png) · [Composer](screenshots/hosted-compose.png) · [Retarget](screenshots/hosted-retarget.png). Captures use disposable Git data and simulated provider responses. They do not establish production authorization.
