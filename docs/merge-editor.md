# Native merge editor

Shift+F4 opens the conflict workspace. Use file and region controls or arrow navigation with workspace focus. Escape leaves the view. Inspect stage labels before choosing a side. The ancestor can be absent. Source panes have independent virtual scrolling and numbered lines. Worker highlighting uses the existing syntax subsystem for supported languages including Rust, JavaScript, JSON and Python. Semantic Theme and Git roles distinguish changes and markers alongside text labels.

The lower result is a GPUI Input in document mode initialized from disk. Click to focus, select with mouse or keyboard, copy and paste, insert tabs and newlines or use Find. Cmd/Ctrl+Z undoes and Cmd/Ctrl+Shift+Z redoes. Up to 32 bounded snapshots support edits and region choices. Review both sides before combining them. Both preserves order and can still produce invalid code. See [publication](conflict-resolution.md).

The history worker generation guards asynchronous loads. The editor keeps up to eight dirty documents in memory across navigation. Reuse requires matching worktree, path, operation, stages and disk content. Copy a stale draft before discarding it. Quit warns about outstanding edits. Repeated confirmation discards them. Crash or restart loses unsaved text. Disk saves survive restart independently of staging.

Whole-string edits and line shaping are bounded but synchronous. The result lacks full source highlighting, a line gutter and soft wrapping. Narrow windows can require scrolling and clip actions. No synchronized source scrolling or frame-time guarantee.

[Dark](screenshots/conflict-editor-dark.png) · [Light](screenshots/conflict-editor-light.png) · [Draft warning](screenshots/conflict-guard.png) · [Binary](screenshots/conflict-binary.png) · [Deletion](screenshots/conflict-delete.png) · [Both added](screenshots/conflict-add.png) · [Continuation](screenshots/conflict-continue.png) · [External change](screenshots/conflict-stale.png)

## Interactive rebase

Check saved draft before replacing an existing checkpoint. Restore in editor only loads matching text. Stale text can be copied for review. Save local draft is explicit and unencrypted. The private planner shares region choices and document editing. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).
