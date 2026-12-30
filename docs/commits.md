# Committing from Flux

Stage changes, inspect Staged and press F9. The composer shows the branch or detached state, staged count, author and any different committer. A nonblank one-line subject is required. The 72-character guide is advisory. An optional multiline body follows a blank line. Flux preserves entered whitespace and adds a missing final LF. Cmd+Enter on macOS or Ctrl+Enter elsewhere reviews the operation. Activate Confirm with the pointer or keyboard. F12 works only while Confirm has focus. Escape dismisses the prompt or returns to review.

## Private local drafts

Save drafts locally in the composer controls persistence for all worktrees. The default is on, including for older libraries. Subject and body survive failed commits, tab changes and normal restarts. Reopen the composer to restore them. Identity fields and amend mode are excluded. A successful commit removes its submitted draft if no newer edit superseded it. Clear draft deletes the selected message. Turning persistence off prevents saving new messages and loading old ones on launch. It does not purge existing files. Clear saved messages explicitly before disabling if necessary.

The private plaintext file `commit-drafts-v1.json` lives in local application data outside the repository. Keys are SHA-256 fingerprints of canonical per-worktree Git directories. Path reuse can reattach a draft, while relocation can strand one. Protect local data and backups. The file is limited to 4 MiB total. Invalid or inaccessible files are preserved and drafts stay session-only. No message contents enter diagnostics. A 300 ms debounce and best-effort quit flush reduce disk writes. A crash, slow shutdown or storage error can lose the latest edit or leave an old draft after commit. Check history before retrying.

## Identity and policy

Git configuration supplies author and committer overrides with user.name and user.email as fallbacks. The Identity form writes both user fields only to the common repository config after confirmation. Linked worktrees share it. More specific overrides can still apply. Ambient author environment overrides and inferred host identities are excluded.

Use standard Git if hooks or signing are required. Configured hook paths, hook configuration or recognized commit, rewrite, reference and index hook files block commits even when a script may be inactive. No hooks run in the mutation backend. Signing is unavailable and commit.gpgSign enabled blocks creation. Non-UTF-8 commit encodings are unsupported. Finish active operations and resolve conflicts outside Flux.

## History changes

The committed tree comes from the validated index. New files on disk and unstaged edits stay out. An unborn branch receives a root commit. Ordinary commits parent the expected tip. A detached commit updates detached HEAD only. Create a branch externally to retain it before switching. Empty ordinary commits are refused.

Amend HEAD preloads the previous message into a blank draft. Existing text is kept. Check the replacement carefully. The new commit preserves original parents, author and author date and uses the current committer. Signed, explicitly encoded or multi-parent tips are excluded. Local remote-tracking containment triggers a warning. No server is contacted, so publication elsewhere cannot be ruled out.

Undo commit is session-only for an ordinary Flux branch commit with a parent. It requires the same repository, branch, tip, index fingerprint, expected single parent and no known remote-tracking containment. Confirmation moves the branch back with a guarded reference transaction. The index and disk remain unchanged. Initial commits, detached commits and amendments issue no undo ticket. Use the reflog to investigate uncertain outcomes before attempting any manual repair.

[Composer](screenshots/staging-composer.png) · [Identity](screenshots/staging-identity.png) · [Success](screenshots/staging-success.png) · [Amend](screenshots/staging-amend.png)

## Switching and merging

Branch edits close the composer and retain the worktree draft. Recheck the active branch and draft before submitting. A [clean merge](merging.md) uses a separate editable message, existing identity policy and two verified parents. It cannot consume an ordinary draft or staged changes. Merge commits are outside limited commit undo.

## [Commit history](history.md)

Commit detail reads an immutable object and can show separate author and committer identities. Signature headers are unverified. Selecting a commit never copies its message into a draft or starts an amend. Copy message is an explicit clipboard operation.

## [Advanced local operations](advanced-operations.md)

Replay uses commit-tree with explicit identities and ordered parents. It refuses unsupported signing or hooks and never consumes the worktree commit draft. Its recovery point is independent of single-commit Undo.

## Conflict workflows

Use Review continuation for an active supported merge, pick or revert. Review all staged paths and edit the operation message separately from F9. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Reword and message-only Edit use the planner document. They leave ordinary composer drafts alone. Folded groups retain the first surviving author. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Linked worktrees

Draft keys use the individual Git directory. A registered sibling can share a commit without sharing its subject or body draft. Close the target and resolve saved drafts before removal or relocation. See [worktree lifecycle and limits](worktrees.md).
