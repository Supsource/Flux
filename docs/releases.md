# GitHub Releases

Under Accounts → Browse choose a repository → Releases. A [release](https://docs.github.com/en/rest/releases/releases) is hosted metadata. A local tag, a hosted ref and a release are separate records. The list may omit drafts the user cannot see. Inspect state, tag, author, plain Markdown source and assets. No release or asset deletion is exposed.

## Draft and publication

1. Choose Local draft → Compose release. Enter an existing hosted lightweight tag, title, notes and prerelease choice. With empty notes, Generate notes on GitHub requests an editable provider suggestion. It can omit changes. Inspect the result before using it.
2. Save locally explicitly before leaving. One plaintext record per profile, build/client namespace, numeric account and repository lives outside the vault and Git. Offline access uses Accounts → Links → Local release draft with a saved association. Disconnect retains data and blocks access until reconnection. No submission occurs on restore. Delete separately. Unsaved edits are volatile.
3. Review hosted draft checks a simple tag (ASCII letters, digits, dot, hyphen or underscore) resolving directly to a commit. Annotated tags, nested tag names and automatic tag publication are unsupported. Flux never runs git push for release creation. It rechecks the target SHA at confirmation and supplies that SHA as target_commitish for creation. GitHub does not offer an atomic existing-tag condition. If another writer deletes the tag during that interval, GitHub can recreate it. Do not coordinate competing tag changes during publication.
4. Confirm creates a GitHub draft. Inspect it separately to edit title, notes and prerelease state, upload an asset or review publication. Publication exposes the release and assets to readers, potentially everyone. Recheck visibility, tag, commit, notes and listed assets. Latest-release selection follows GitHub defaults. Published release editing is browser-only.

The local file holds a revision, save time, draft text, tag, optional hosted identity and update timestamp, prerelease selection and existing asset metadata. There is no saved upload content. Caps are 256 KiB per record, 256 title bytes and 32,000 note bytes. Same-directory atomic saves reject stale revisions, other targets and unreadable files. The commit is resolved during review. Restoring text does not restore authority to send. Local drafts survive successful sends. Reopen Local draft to handle conflicts.

## Transfers and outcomes

For a mutable hosted draft, select one nonempty regular file up to 32 MiB with a simple ASCII filename. Flux reviews the filename, size, target and SHA-256 and re-reads the bytes before upload. It checks the draft revision and conflicts, uses the fixed uploads.github.com endpoint and verifies the returned asset against the hosted asset list and digest. There is no replacement or automatic cleanup of remote assets. Review for sensitive information. Download uses [isolated transfer handling](workflow-logs.md).

Flux reserves a scoped operation record before submission, rechecks the hosted state and reports uncertainty on unverifiable outcomes. An absent digest after upload, stale listing or response loss can leave a durable block. Check GitHub directly. Never infer failure from a timeout or blindly repeat. There is no cross-service transaction, automatic reconciliation or automatic receipt cleanup. Concurrent remote edits between verification and sending remain possible.

[Setup](github-app-setup.md) · [Native release browser](screenshots/delivery-releases.png) · [Publication fixture](screenshots/delivery-publish.png). Provider testing is simulated.
