# Credentials and resolution

## Persistence

Only flux-auth's Vault adapter handles durable grants. [keyring 3.6.3](https://docs.rs/keyring/3.6.3/keyring/) uses macOS Keychain, Windows Credential Manager and Linux Secret Service (session D-Bus, encrypted session support). Production builds do not select a mock store. The native test uses a fresh random service with synthetic material. A missing key, access failure and backend error are separate results. A backend can report a locked or denied store as a generic platform failure. Oversized grants can exceed platform limits.

The service name starts with org.fluxdesktop.github and includes a SHA-256 digest of the profile metadata path, debug flag and public client ID. The entry name includes the GitHub numeric ID. This digest separates namespaces and provides no secrecy. A mode or profile move can strand entries. No credential enumeration or automatic migration occurs.

The corresponding github-v1.*.json file in local data holds numeric IDs, logins, optional display names, connection and last verification times in Unix seconds and the default ID. These fields are private local metadata. Repository registry entries store optional numeric IDs and UTF-8 remote name overrides. No credential, device code, API response or remote URL belongs in either file.

The desktop process holds the production profile lock. A nonblocking service mutex serializes account operations including refresh. A busy result requires retry. Sign-in verifies identity before writing the grant, then persists a synced temporary metadata file by replacement. On first-save failure Flux attempts credential deletion. Disconnect deletes the credential first. These stores share no transaction. A crash can leave an orphan, stale metadata or a rotated token without a saved successor. Reconnect the same ID to repair it. Unlisted entries are never offered for transport. Repeated deletion tolerates a missing secret. Corrupt metadata blocks account operations. Preserve a backup before repairing or moving the file. Revocation in GitHub remains available independently.

Before use, Flux checks supplied lifetimes with a 60-second margin, [refreshes eligible device grants](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/refreshing-user-access-tokens), verifies /user and replaces the grant including the rotated refresh token. GitHub permits device-flow refresh without a client secret. A grant with no expiry relies on provider validation. Expired refresh grants or identity failures require reconnection. Refresh and sign-in never probe another account.

## Transport choices

1. Public URL and local clones bypass account resolution. SSH always uses OpenSSH. No GitHub token is sent to either.
2. For account operations validate the canonical HTTPS destination first. Resolve explicit operation, named remote, repository, then application default in descending order. A missing winner or no selection fails closed. Never cycle through credentials. The transfer picker suggests the highest-priority linked account. Anonymous is initially selected. Choose the account explicitly to authorize a specific operation. Fetch all never uses Flux credentials.
3. Retrieve only that ID and verify the provider-issued ID again. Rebuild the destination from validated owner and name. Do not trust clone URLs or pagination links from API bodies.
4. macOS and Linux use Flux's own short-lived [Git credential helper](https://git-scm.com/docs/gitcredentials) for supervised clone, fetch, pull transfer, push, publication and remote tip verification. Remote authorization requires the canonical HTTPS URL with a .git suffix. An operation can use only its selected endpoint. Windows authenticated transport is unavailable pending protected IPC. Manual clone paths remain available.

The SSH command uses BatchMode, strict host checking and [OpenSSH -F none](https://man.openbsd.org/ssh). Standard SSH URLs and user@host:path can use a running agent, default key paths and known hosts. Verify a new fingerprint outside Flux against a trusted source. Stop on changed keys. Check installed ssh, agent socket, loaded identities, hostname and permissions if authentication fails. Custom aliases, IdentityFile, ProxyCommand and Match exec are excluded to avoid executing user or repository-controlled programs. No keys are imported or created. Diagnostic matching is best effort for English messages. A split or localized message can yield the generic clone failure.

User credential helpers including Git Credential Manager, osxkeychain and arbitrary shell commands are excluded. They can spawn other programs, prompt or return an unintended account. Flux does not modify their configuration. Use the explicit picker, trusted SSH or clone externally and open locally. See [security assumptions](security/authentication.md).

## GitHub platform

During successful refresh, cancellation after rotation still permits identity validation and secure replacement. No subsequent transfer should start after cancellation. [Submission receipts](github-publication.md) contain no credential material.

## Pull request integration

[Review drafts](code-review.md) are private plaintext files in the profile. Receipts and drafts survive account removal. Their paths include the service namespace and numeric IDs. Remove drafts explicitly before disconnecting.

## Local collaboration files

Only the existing vault holds grants. Drafts, cached topics and receipts have a separate [plaintext retention policy](collaboration.md). Account removal does not erase these files.

## Temporary links

Signed job-log and asset locations are transient bearer capabilities. Never persist or log them. Only the API and fixed upload origin receive the GitHub credential. See [transfer isolation](workflow-logs.md).
