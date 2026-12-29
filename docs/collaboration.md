# Collaboration implementation and limits

## Boundaries

The desktop Accounts panel owns navigation and editors. A background worker calls flux_auth::Service::collaborate with a pulls::Project, collaboration::Task and cancellation handle. Screen carries a list, detail, local archive or verified number. Kind, Identity, Topic, Comment, Draft and Operation are shared by Issues and Discussions. Pull reviews retain their specialized diff and review models. They share the same session, HTTP transport, account verification and write reservation code. No new crate, dependency or additional runtime.

Online requests check the numeric user and repository before using the fixed GitHub API origin. Repository names are routing hints. The current application serializes these jobs with the account writer. Closing the panel cancels between exchanges and rejects stale completions by generation. It cannot recall a sent request. The transport limits each response to 1 MiB and uses a 15 second request timeout. There is no startup query, background sync or automatic retry. Page limits bound the active view, not total records on GitHub.

## Private local data

Opening a detail automatically remembers a snapshot (including body and metadata, excluding comments) for Local activity. Treat these files as private **plaintext**. The profile, build and client registration namespace plus numeric account and repository isolate collab-v1 files. They are outside Git, ordinary settings and the token vault. Same-directory temporary file replacement with sync uses private tempfile defaults, subject to platform directory access. No protection against a compromised local account, backups or disk snapshots is implied.

Up to 12 recent topics and one explicitly saved draft share 1 MiB per account/repository. Old topics drop first. No global expiry across repositories. Save draft before leaving an editor. Unsaved edits are volatile. Drafts hold operation, title (256 bytes), body (32,000 bytes), optional category, target and relevant comment identifiers, plus archive save time and revision. Saving checks the local revision and refuses unrelated replacements. Open Local activity to restore or explicitly delete an existing draft. No transfer between accounts. Sending does not delete the saved copy. Account removal retains the file but blocks use until that identity reconnects. Clear recent topics and delete drafts separately before disconnecting. Invalid files are preserved and can block access.

## Review and uncertainty

On stale errors, keep the saved draft, inspect the latest online version and reconcile manually before preparing a fresh edit. Flux checks node identity, repository and provider update time before sending. These are separate reads and writes. Concurrent changes between them or within timestamp precision can escape detection. No atomic compare-and-swap is promised.

A synchronized exclusive receipt precedes each send. It records operation, time, account, repository and applicable number, with a fingerprint in the filename and numeric response ID when available. No body or token is stored in receipts. Fingerprints are not encryption. Known rejections can release the reservation. Flux reads back changes before showing verified success. A lost response, incomplete verification or GraphQL mutation error can leave a pending receipt across restart. Inspect GitHub under the correct identity before further action. Do not change text to bypass duplicate prevention. There is no automatic reconciliation queue or receipt cleanup. Identical submissions can remain blocked even after success. A different revision or payload changes the fingerprint. Neither the client nor GitHub guarantees exactly-once delivery.

## Rendering and validation

Only bounded text (8,192 characters and 120 lines per preview) is rendered with simple headings, lists and fenced code. No embedded HTML execution, remote image loading, arbitrary link activation or provider-supplied commands. Up to three standalone #numbers from body prose offer explicit same-repository GitHub links. This heuristic skips fenced and inline code lines and does not infer relationship type. Browser sessions may use a different identity.

Native macOS captures under screenshots/collab-* use a temporary simulated account and injected view data. The normal build contains no fixture entry point. HTTP fixtures exercise logic without validating live scopes, GitHub App registration, installation policies, provider schema or real writes. Windows and Linux runtime behavior remains unverified.
