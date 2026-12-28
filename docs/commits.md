# Committing from Flux

Stage changes, inspect Staged and press F9. The composer shows the branch or detached state, staged count, author and any different committer. A nonblank one-line subject is required. The 72-character guide is advisory. An optional multiline body follows a blank line. Flux preserves entered whitespace and adds a missing final LF. Cmd+Enter on macOS or Ctrl+Enter elsewhere reviews the operation. Confirm with F12 or the button. Escape dismisses the prompt or returns to review.

Drafts belong to open repository tabs. They survive file changes, tab switching and failed commits. Clear draft explicitly to discard one. A successful commit clears its submitted revision. Closing the tab or quitting loses the in-memory draft. Messages are excluded from preferences, logs and the session registry.

## Identity and policy

Git configuration supplies author and committer overrides with user.name and user.email as fallbacks. The Identity form writes both user fields only to the common repository config after confirmation. Linked worktrees share it. More specific overrides can still apply. Ambient author environment overrides and inferred host identities are excluded.

Use standard Git if hooks or signing are required. Configured hook paths, hook configuration or recognized commit, rewrite, reference and index hook files block commits even when a script may be inactive. No hooks run in the mutation backend. Signing is unavailable and commit.gpgSign enabled blocks creation. Non-UTF-8 commit encodings are unsupported. Finish active operations and resolve conflicts outside Flux.

## History changes

The committed tree comes from the validated index. New files on disk and unstaged edits stay out. An unborn branch receives a root commit. Ordinary commits parent the expected tip. A detached commit updates detached HEAD only. Create a branch externally to retain it before switching. Empty ordinary commits are refused.

Amend HEAD preloads the previous message into a blank draft. Existing text is kept. Check the replacement carefully. The new commit preserves original parents, author and author date and uses the current committer. Signed, explicitly encoded or multi-parent tips are excluded. Local remote-tracking containment triggers a warning. No server is contacted, so publication elsewhere cannot be ruled out.

Undo commit is session-only for an ordinary Flux branch commit with a parent. It requires the same repository, branch, tip, index fingerprint, expected single parent and no known remote-tracking containment. Confirmation moves the branch back with a guarded reference transaction. The index and disk remain unchanged. Initial commits, detached commits and amendments issue no undo ticket. Use the reflog to investigate uncertain outcomes before attempting any manual repair.

[Composer](screenshots/staging-composer.png) · [Identity](screenshots/staging-identity.png) · [Success](screenshots/staging-success.png) · [Amend](screenshots/staging-amend.png)
