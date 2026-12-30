# Staging and restoring changes

Use Unstaged, New and Staged above Changes to filter. A mixed file belongs to two groups. Index and Disk letters describe independent edits. Selecting a filter also chooses the relevant comparison. All shows both columns.

## Files

Click a path, modifier-click to toggle more paths (Cmd or Ctrl), or use the file context menu. Shift-click toggles membership. In Tree, Cmd/Ctrl-click a directory to mark matching descendants in the current filtered list. Checkmarks identify marked paths. F6 stages the selection and Shift+F6 unstages it. Stage all and Unstage all use the repository status across filters. New files are eligible, ignored files are excluded. Review the count and path sample, then Confirm (F12 only when Confirm has keyboard focus) or Escape. Inspect the full selection before confirming large batches.

Staging takes the whole current file, including edits beyond any earlier staged version. Unstaging restores the HEAD entry to the index or removes the entry on an unborn branch. Disk bytes stay in place. A staged rename includes both names when unstaged. For an unstaged move select both deletion and addition. Git infers renames. Regular binary content, deletions, executable modes and symbolic link targets can be staged within the reader budgets (4 MiB per source, 64 MiB retained batch). Submodules and unsupported conversions can block a batch.

## Text selections

Choose Unstaged to stage or Staged to unstage. Turn off Ignore spaces. Use the hunk header or F5 on the current hunk. Click changed line markers to select individual additions and removals, Shift-click for a range on one side and use Shift+F5. A replacement requires selecting both halves to replace the original line. Review the line count and confirm.

The engine recomputes both sides and splices source lines in aligned order. Unselected edits retain their index version. There is no fuzzy patch application. Context, wrapped fragments and display row numbers are never patch offsets. Ambiguous missing final newlines, Combined, whitespace filtering, non-text bodies, LFS pointers, changed paths or modes and normalized inputs are excluded. No automatic whole-file fallback occurs.

Explicit text or EOL rules can normalize CRLF on whole-file staging even with autocrlf true or input. Explicit -text keeps bytes intact. Automatic text detection, active autocrlf without explicit rules, external filters, ident and working-tree encoding remain outside the [supported subset](compatibility.md). Configured index hooks block publication. Use standard Git for these repositories. After a stale selection or lock warning refresh and review again. Never delete another writer's lock.

## Restore

For a supported tracked text modification or deletion choose Unstaged and Restore. This replaces one working file with index content. Review the path before confirming. Use the recovery command in the palette before restoring another file. Recovery checks the current index, file bytes and permissions. Later edits can prevent it. See [safety and retention](repository-mutations.md). No directory, untracked, partial or bulk discard is available.

[Files](screenshots/staging-files.png) · [Hunks](screenshots/staging-hunks.png) · [Selected lines](screenshots/staging-lines.png) · [Restore](screenshots/staging-restore.png) · [Lock refusal](screenshots/staging-lock.png)

## [Advanced local operations](advanced-operations.md)

Stash restores can rebuild a separate index tree. Apply without index leaves changes unstaged. Mixed reset refuses staged changes. Refresh the selection and review the new index before staging again.

## Linked worktrees

Each linked checkout has its own index. Opening a sibling refreshes against that index and its working files. Worktree creation uses Git’s own new checkout index. A dirty or staged target cannot be removed through the manager. See [worktree lifecycle and limits](worktrees.md).
