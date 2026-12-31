# Local stashes

Choose Stashes or Shift+F3. The list reads the shared stash reflog, newest first. Search applies to loaded reflog messages, IDs and actors. Select an entry, inspect its parents or open the commit graph. The shared read-only viewer compares base to working tree, base to index, index to working tree or the untracked parent to the empty tree. A missing layer may report unavailable. Branch at stash base opens ordinary branch creation. Switching and applying are separate, explicit actions. An interrupted sequence leaves any created branch in place.

## Save

Review the current repository first. Optionally type a message and enable Untracked, then choose Save stash and review the paths. Tracked index and working content are always included. Untracked files are opt-in, excluding ignored paths. There is no path selection, ignored-file option or keep-index mode. Saved content is readable by anyone with object access to the repository. Avoid saving secrets.

The stash commit has the original HEAD and an index commit parented by HEAD as parents. An optional third parent is an independent root containing extra files. The supplied message lives on the working commit. The reflog uses a fixed Flux label to keep user messages out of command arguments. Inspect stash parents to see the subject. The engine creates the ref with its expected old value before clearing saved changes. Failure can leave both stash and local changes. Raw capture is limited to 64 MiB per file batch and existing file limits.

## Restore and remove

Apply requires the exact original base and a clean index and checkout, including no ignored or untracked files. The default leaves restored changes unstaged. Apply with index also restores the staged tree. Both retain the stash. A mismatched base, overlapping untracked parent or uncertain merge blocks the operation. No checkout of the base is implicit.

Pop with index restores and verifies first. Drop only removes a stash. Both require a separate confirmation and the sole entry in a complete reflog. Flux rechecks the immutable ID while holding a prepared deletion transaction. It cannot safely delete an arbitrary position while other writers can reorder entries. A partial pop means the restore succeeded and removal needs inspection. Do not reapply automatically. A [recovery ref](recovery.md) protects the object even after removal. Shared stash state can change from another worktree. Reload before acting on a stale list.

[Native stash view](screenshots/advanced-stashes-dark.png) · [Layer comparison](screenshots/advanced-stash-dark.png)

[Light stash view](screenshots/advanced-stashes-light.png)

## Conflict workflows

Apply with conflicts retains the stash and supports one overlapping regular edit without a staged or untracked layer. There is no stash continuation commit. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Linked worktrees

The stash stack belongs to the common repository. Applying a stash targets the active checkout. Dropping or popping affects every sibling. Switching never stashes or applies anything automatically. See [worktree lifecycle and limits](worktrees.md).
