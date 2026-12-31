# GitHub integration

Open GitHub accounts through Settings or Cmd/Ctrl+Shift+P → Accounts. Select **Browse** for the intended account. Local startup and account metadata display make no API call. [Setup](github-app-setup.md) covers authorization.

## Boundaries

- flux-auth owns Service, typed Action requests and Reply, including PageInfo. The private API adapter uses the existing Rust HTTP stack, a sensitive authorization header and [REST version](https://docs.github.com/en/rest/about-the-rest-api/api-versions) 2026-03-10. Fixed GitHub.com origins, direct TLS, no redirects, six-second connect and 15-second request limits, and one MiB bodies constrain each exchange. Errors omit provider bodies. GraphQL and arbitrary hosts are outside this client.
- hosting.rs validates Repo, Owner, Permissions and Parent. Numeric IDs are identity. Names and URLs are current routing information. The client constructs destinations locally. Display fields are bounded and control characters removed. publication.rs handles [hosted submission](github-publication.md).
- flux uses GPUI background jobs, cancellation checks between requests and generation checks before delivering results. In-flight blocking HTTP can run to its deadline. Account operations are serialized. A busy response never changes accounts.
- flux-core stores historical account/repository ID pairs keyed by registry entry and remote name. Existing entries start without associations. flux-git retains remote inspection, transport, checkout and all Git writes.

## Finding and verifying repositories

The authenticated repository list is sorted by full name. Each page holds at most 30 rows. Search the current page by name or combine **org:**, **owner:login**, **private:**, **public:**, **fork:** and **archived:**. Organization status comes from each visible owner. This cannot enumerate memberships or invisible installations. Select a row for a fresh name and ID check, visibility, branch, language, update time, fork parent when available and reported user access. User permissions are advisory. GitHub may deny the app. External links open in the system browser whose signed-in account can differ.

[Pagination](https://docs.github.com/en/rest/using-the-rest-api/using-pagination-in-the-rest-api) uses the next relation as a flag and constructs page numbers locally. No server URL receives a forwarded credential. Duplicate IDs within one page reject the page. Pages replace each other. Changes between calls can shift rows, cause repeats across pages or hide results. Refresh before deciding. Quota metadata comes from response headers. On supported [rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api), wait for Retry-After or quota reset. No automatic retry or account fallback occurs.

Refresh keeps one in-memory fallback page for that same account and page on network, timeout or limit failure. It is marked stale. Navigation, account removal and access failures discard rows. No repository responses, descriptions or permissions are persisted. Conditional revalidation would need account-specific validators and a retained response. The current implementation requests fresh data on demand. Offline access is limited to this fallback, saved identities and ordinary local operations.

Use **Links** to verify a current remote's fetch destination. This explicitly sends the supported owner/name to GitHub. Canonical HTTPS and recognized GitHub SSH forms are parsed separately from credential routing. Conflicting or unsupported Git configuration can block inspection. Save the verified numeric pair explicitly. Forget ID clears the historical association only. A changed local URL can verify after a rename or transfer if it still resolves to the same number. Flux refuses redirects and mismatched IDs. Update stale remotes explicitly in F4. Historical associations do not authorize a push.

Clone opens existing destination review. Before handing a credential to Git, Flux checks the exact selected URL and numeric account and repository again. Successful registration saves the origin pair. Provider verification and Git transfer cannot be atomic. Direct URL clones retain the existing account-free path. Windows authenticated transport remains disabled.

## Native fixtures

These [accounts](screenshots/github-accounts.png), [filtered browser](screenshots/github-browser.png), [overview](screenshots/github-overview.png), [links](screenshots/github-links.png), [clone](screenshots/github-clone.png), [offline](screenshots/github-offline.png) and [denial](screenshots/github-denied.png) captures use simulated data in a disposable macOS profile.

## Pull request integration

From a verified overview open [Pull requests](pull-requests.md). The account and repository numbers are pinned across every network operation. An in-memory page is discarded when leaving the board.

## Collaboration

[Issues](issues.md) use REST and [Discussions](discussions.md) use GraphQL. Each request sequence starts from an explicit Project. No Git command runs for browsing. The browser handles [notifications](notifications.md).

## Delivery requests

The account-scoped delivery service reuses the pull session, numeric identity lookup, writer exclusion, rate-limit handling and reservations. REST pagination requests at most 20 rows per page. Binary responses follow the narrower [transfer policy](workflow-logs.md).

## Linked worktrees

Issue creation of a local worktree and PR snapshot review require an active local entry linked to the provider account and numeric repository. Neither action sends a new provider request or copies credentials. Live verification remains outstanding. See [worktree lifecycle and limits](worktrees.md).

## Hosted stacks

[Stack discovery](stacked-pull-requests.md) requires explicit inspection. A same-name open PR is an adoption candidate only. Check numeric identities and both endpoints before linking.
