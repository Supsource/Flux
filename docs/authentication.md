# Optional GitHub accounts

Local work, Git author configuration, SSH and public URL clones require no Flux sign-in. Opening Accounts loads local metadata only. **Saved locally** records a previous successful identity check. Use **Verify** for a fresh check. Browser sign-in, validation and repository discovery require network access. Production authorization and private clones still require registration and live verification.

## Register a GitHub App

1. Create a separate [GitHub App registration](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/registering-a-github-app) for development. Use your own name and homepage, enable **Device flow**, leave token expiry enabled and disable webhooks. No callback listener or backend is used.
2. Request **Contents — Read-only** for HTTPS clone and fetch, or **Contents — Read and write** for an installation explicitly intended to push. GitHub provides mandatory Metadata read access for listings. Public profile identity uses the authorized user endpoint. Leave account, organization, email, issues, pull requests and unrelated write permissions unset. Install on selected repositories only. Review organization approval and SSO requirements. Sign-in alone cannot grant access beyond the overlap of installation, app and user permissions.
3. Copy the public GitHub App **client ID** (Iv prefix). Never use a borrowed ID, application number, client secret, private key or personal token here. Run the debug build with `FLUX_GITHUB_CLIENT_ID='<your public client ID>' cargo run -p flux`. The debug executable reads the launch environment. GUI launchers may lack terminal variables.
4. The release maintainer must register a separate public production app with the same minimal grants and set `FLUX_GITHUB_CLIENT_ID` **during** `cargo build --release --locked -p flux`. Release builds embed only this public identifier. No registration ships here. Missing or malformed IDs leave local features available. Changing the ID or build mode switches account namespaces. Return to the previous configuration to disconnect its accounts.

Flux uses the [GitHub App OAuth device grant](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app). This avoids a loopback server, custom URL handler, PKCE redirect handling and embedded client secret. GitHub App registration permits narrowly selected repository permissions. A manual PAT form would add secret entry and clipboard risk. Neither classic nor fine-grained PAT entry is offered. GitHub Enterprise and arbitrary provider URLs are unsupported.

## Permission changes and remote writes

Follow [GitHub App permissions](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/choosing-permissions-for-a-github-app). Keep read-only installations available for browsing and fetching. To opt into push, the app owner must configure Contents read and write. An installation administrator may need to approve increased permissions. Select the intended repository and check the user's organization membership, SSO and branch rules. Reauthorize with Reconnect after changes. Flux never changes the registration or expands permissions itself. The Workflows repository permission can also be required to modify files in .github/workflows. It is excluded from the baseline.

A verified identity or repository list does not prove write access. Before a single authenticated transfer Flux validates and, when supported, refreshes the selected user's grant. A failed transfer does not trigger automatic replay. Verify an ambiguous push at the intended branch before considering another attempt. Registration, hosted account access, live rotation and authenticated Git transfers still require authorized end-to-end testing.

Device flow works without a confidential desktop secret or inbound callback. It requires users to resist code phishing. GitHub's [security guidance](https://docs.github.com/en/apps/creating-github-apps/about-creating-github-apps/best-practices-for-creating-a-github-app) favors authorization code with PKCE for public clients. Evaluate a verified redirect, state validation and per-session verifier before replacing device flow. Flux ships one authorization mechanism.

## Connect and switch

Open Settings → GitHub accounts or search **Accounts** in Cmd/Ctrl+Shift+P. Choose Connect, request a code, open GitHub and enter only the code from your own active Flux window. Check the account and permissions in your browser. Never share this code. Copying can expose it to clipboard history. Esc cancels polling. A denied or expired attempt needs a new code.

The first account becomes the default. Connect another to keep both. Set default changes future inheritance. **Reconnect** requires the same GitHub numeric user ID. Usernames can change. **Remove** deletes local credentials and metadata after confirmation. Revoke separately in [GitHub settings](https://github.com/settings/apps/authorizations). Repository links remain so a missing account cannot silently switch to another one. No Git author fields are changed.

Use **Links** to toggle the current repository or a named remote for that user. Only GitHub HTTPS destinations qualify. Remote names are local preferences and prove no host identity. **Browse** is an explicit per-operation choice. Cmd/Ctrl+Shift+C → Browse GitHub accounts opens the same list. Filter the current page of 30 by owner or repository, move between pages and select a row. Review the verified details and choose Clone. Confirm the destination parent, folder and optional advanced choices. The selected URL and identity stay paired. Successful registry insertion links that repository. Direct URL entry never tries stored accounts.

## Errors and limits

- Missing credentials, revoked grants, a failed refresh or a different identity require reconnection. For unavailable storage, unlock the OS store and check access. No plaintext fallback exists.
- If discovery is empty, check the page filter, installation selection and repository grants. Next uses the GitHub Link relation. Remote changes can shift rows between pages. Only the current page is retained. No API search beyond that page is implied.
- Rate limits, connectivity failures and timeouts require a later manual retry. HTTP requests use fixed GitHub endpoints, certificate verification, no redirects, no proxy, 6 s connect and 15 s global budgets and a 1 MiB response limit. Each user-requested page or clone checks identity first. No launch-time validation or background sync runs.
- Device polling respects the supplied interval and adds five seconds on slow-down. Cancellation is cooperative between blocking calls. See [credential handling](credentials.md) and the [threat model](security/authentication.md).

## Native previews

[Empty](screenshots/auth-empty.png) · [Consent](screenshots/auth-signin.png) · [Configuration error](screenshots/auth-error.png) · [Simulated code](screenshots/auth-device.png) · [Simulated switcher](screenshots/auth-accounts.png) · [Narrow window](screenshots/auth-narrow.png) · [Simulated links](screenshots/auth-links.png) · [Simulated discovery](screenshots/auth-browser.png)

These native macOS captures used an isolated profile and temporary test driver. No live GitHub grant or private content appears.

## GitHub platform

See [registration and permissions](github-app-setup.md) before enabling optional creation. Browse opens a verified overview before clone. [Hosting links](github-integration.md) are separate from credential preferences.

## Pull request integration

See [review grants](github-app-setup.md) before enabling pull operations. An account must be explicitly selected and validated for network work.

## Collaboration access

A connected GitHub App user token is revalidated for online collaboration. No installation token, classic PAT or browser cookie fallback. Local activity requires saved account metadata. Browser identity is independent. See [setup](github-app-setup.md).

## Optional delivery grants

The same explicit GitHub App account drives [Actions and releases](github-app-setup.md). No automatic grant upgrades or installation-token fallback. Local draft access requires saved account metadata and no network.

## Linked worktrees

A family hint is never account authorization. New entries do not inherit stored account choices from a neighboring checkout. Recheck the explicit link before using an authenticated operation. See [worktree lifecycle and limits](worktrees.md).

## Hosted stacks

Stack inspection binds the selected numeric user to the verified project. Local composition storage is separate from vault access. Live permission and renewal tests remain outstanding.
