# GitHub pull requests

Open Cmd/Ctrl+Shift+P → Accounts → Browse, select the repository and choose **Pull requests**. Alternatively verify a fetch repository from Links. The operation is scoped to that GitHub.com account and repository. It works without a local checkout. The browser uses Open, Closed or All, ordered by recent updates. Filter the current page by number, title or author. Closed includes merged requests.

## Identity and retrieval

The worker entry point is flux_auth::Service::pull(Project, Query, Cancel) by reference for the project and cancellation handle. Project pins the numeric account and repository alongside the routing name. The shared client checks identity, installation visibility and destination on network jobs. Pull contains the provider number and database ID. Revision pins the base repository, both ref names, both commit IDs and optional source repository number. A missing fork is displayed explicitly. A moved name requires fresh repository verification. Neither a registry entry nor a branch name proves identity.

The GPUI board in crates/flux/src/accounts/pulls.rs owns one page and one cancellable generation. On navigation, a second detail read brackets paged data retrieval. An unexpected revision fails closed. Refresh explicitly accepts a newly retrieved revision, clearing transient file state. Concurrent changes between checks remain possible. Cancel stops further work between bounded HTTP exchanges. Closing drops the page. Local Git and offline startup remain independent. There is no persistent cache of private pull responses.

The [REST pull endpoints](https://docs.github.com/en/rest/pulls/pulls) return pages of at most 20 in Flux. Next comes from the Link relation. Requests reconstruct their own paths. Duplicate pull IDs on a page are rejected. Updates can reorder successive pages. GitHub can cap pull commits at 250 and files at 3,000. Counts above these limits cannot be fully enumerated. Treat missing patches and unavailable checks as unknown. Commits shows provider SHAs and messages. Files uses the [review projection](code-review.md). Conversation, Reviews and Inline are separate streams, not a combined event history.

## Create and manage

1. Publish any local branch separately with F4. Confirm the account, destination and upstream using [remote review](remote-operations.md).
2. From the browser choose New pull request. Supply two already published same-repository branches, a title and an optional description of up to 32,000 bytes. The supported branch subset uses ASCII letters, digits, underscores, hyphens, dots and slash-separated components.
3. Compare resolves both exact heads and requires a positive ahead count in the provider comparison. Check both SHAs before creating. Flux repeats the checks before POST and verifies the returned pull. GitHub's creation endpoint accepts branch names, so this sequence cannot lock the refs.
4. Close and reopen require explicit confirmation and provider verification. The GitHub page is available for unsupported operations. See [merge safeguards](pull-request-merging.md).

Supported creation opens a regular pull request. Draft creation, editing metadata, requesting reviewers, labels, cross-fork creation, local pull checkout and automated history navigation are deferred. Existing fork pull requests can be inspected. No automatic fetch, checkout, dependency installation or test execution occurs.

## Native captures

Simulated [browser](screenshots/pr-browser.png), [overview](screenshots/pr-overview.png), [conversation](screenshots/pr-conversation.png), [commits](screenshots/pr-commits.png), [creation](screenshots/pr-create.png) and [checks](screenshots/pr-checks.png) on macOS. These fixtures do not demonstrate live API authorization.

## Issue entry point

An [issue](issues.md) can suggest a head, title and neutral reference in the [editable description](screenshots/collab-pull.png). Both the title and description are verified after submission. Use Edit to return to the composer before creating. A suggested name carries no proof of publication. Verify both remote heads separately.

## Actions lookup

Checks → Find Actions runs queries the exact reviewed head SHA in the base repository. Fork and synthetic merge runs may not appear. No approval or mergeability is inferred.

## Linked worktrees

A same-repository PR whose exact head is already referenced locally can offer a detached worktree. This is a point-in-time snapshot. There is no automatic fetch, fork checkout, update subscription or hosted mutation. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

A local parent relationship does not create a pull request or change its base. Hosted synchronization and review ordering are deferred.

## Hosted stacks

[Stack composition](stacked-pull-requests.md) targets the declared parent branch. Draft PR creation and saving local Markdown are separate actions. Existing descriptions are preserved.
