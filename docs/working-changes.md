# Working changes

Open a working repository with Cmd/Ctrl+O. The Changes pane selects the first changed file. Click the count to filter by All, Staged, Unstaged, Untracked or Conflicts. Show ignored requests an additional status scan and enables the Ignored filter. The count is a file count. A mixed file appears in both relevant groups.

**Index · Disk** shows staged and working changes separately. A means added, M modified, D deleted, R renamed, C copied, T type change, ? untracked, I ignored and ! conflict. A dot means unchanged. The header reports line counts only for the selected text comparison.

Use Filter files to match a substring of the relative path. Tree groups paths and shows descendant counts. Click a folder to toggle it. Flat shows the parent below each filename. Drag the Changes edge to resize. Narrow windows use a Files back button. Each open tab retains its path, filter, folder expansion, comparison, find field and vertical scroll handles in memory. Switching cancels obsolete work. Closing releases this state.

## Read a change

- **Combined** compares HEAD with disk, including unstaged edits. **Staged** compares HEAD with the index. **Unstaged** compares the index with disk. Choosing the staged or unstaged filter also chooses that comparison. An empty comparison can be correct even for a changed path.
- **Inline** shows old and new numbers in two gutters. **Split** aligns old and new rows in a single scrolling list. Drag the center divider to adjust the ratio. At less than 500 logical pixels of viewer width, Flux temporarily uses inline. Use horizontal scrolling or focus the viewer and press Left or Right. Wrap breaks lines into visual rows with blank continuation gutters.
- Select a folded line count to reveal that run, including leading and trailing context. In Diff options choose Expand all or Collapse. Context cycles through 3, 6, 12 and 0 lines. Expanding intervening context can merge hunks.
- The viewer settings icon opens Diff options. Toggle visible spaces and tabs, wrap, syntax, intraline emphasis, or cycle the code font from 11 to 16 px. Ignore spaces changes computation and shows a warning. Whitespace is significant by default. These settings and the preferred presentation are stored locally with the registry. Search terms and source content stay out of persistent settings.
- For binary or unavailable files, inspect endpoint sizes, object IDs and modes where known. Recognized raster images appear side by side. Click Fit to cycle 100%, 200% and 400%. Scroll the individual preview to pan. Missing sides show Absent. Conflicts need resolution elsewhere.
- A loading indicator accompanies background work. Limits and failures retain file navigation. Refresh with Cmd/Ctrl+R after an external repair or missed event. See [limits and raw byte semantics](diff-engine.md).

## Keyboard and selection

Use Cmd on macOS and Ctrl elsewhere.

| Shortcut | Result |
| --- | --- |
| Cmd/Ctrl+Shift+P | Search available commands including focus, view, context, editor and copy actions |
| Cmd/Ctrl+Shift+F | Focus the changed-path filter |
| F8 / Shift+F8 | Next / previous file |
| Up / Down in the navigator | Previous / next file |
| Enter in the filter | Focus the viewer |
| F7 / Shift+F7 | Next / previous hunk |
| Cmd/Ctrl+F | Toggle find |
| Enter / Shift+Enter in find, Cmd/Ctrl+G / Shift+Cmd/Ctrl+G | Next / previous match |
| Escape | Dismiss the current local controls or close find and focus the viewer |
| Page Up / Down, Home / End | Move through the focused comparison |
| Cmd/Ctrl+C | Copy a selection |

Find performs a literal, single-line search of unfolded source rows, including removed and added lines. Inline counts a context line once on the new side. Split searches each displayed side. Expand all to include folded context. Omitted rows and metadata are excluded. Aa switches from ASCII case folding to exact comparison. The count caps at 10,000 and shows a plus sign at the cap. No regex engine is exposed.

Drag within one source or Shift-click to extend the selection. Copying a range includes intervening original source bytes, even across folded rows. Line numbers copy the corresponding source line with its original ending. Click a hunk header to copy that hunk. Copy text exports the comparison as readable inline text with change signs and fold markers. **These exports are for reading and do not produce apply-ready patches.** Copy reference uses the selected side, path and line. Path actions copy relative or absolute Unicode paths.

Edit externally and Reveal require a regular local working file. The editor action is offered on text comparisons and targets the current disk file even while looking at a staged version. It requests TextEdit on macOS, Notepad on Windows or an installed gedit, Kate or GNOME Text Editor on Linux. No default association, shell command or repository-defined editor is executed. Opening a file explicitly hands it to another application with its own behavior.

## Native captures

[Dark inline](screenshots/diff-inline-dark.png) · [Light inline](screenshots/diff-inline-light.png) · [Tree and split](screenshots/diff-split.png) · [Staged](screenshots/diff-staged.png) · [Unstaged](screenshots/diff-unstaged.png) · [Find](screenshots/diff-search.png) · [Images](screenshots/diff-image.png) · [Binary metadata](screenshots/diff-binary.png) · [Large file](screenshots/diff-limit.png)

## Local edits

Use the [staging controls](staging.md) for files, hunks, lines and supported restoration. F9 opens the [composer](commits.md). Review and confirm before publication. If an external edit invalidates a plan, [refresh and review again](screenshots/staging-stale.png).

## Comparing commits

[View diff](branch-comparison.md) opens a separate read-only file navigator. Select a file for inline or split review. Hunk navigation and text search remain available. Staging shortcuts, restoration, external editing and commit controls are unavailable. Choose Working changes to leave the comparison.

## [Commit history](history.md)

The clock beside a file in the viewer searches HEAD for its literal path. A new untracked path can have no results. History remains read-only even if a historical name matches a dirty local file. F3 returns to Working Changes.

## [Advanced local operations](advanced-operations.md)

Use the Stashes button to start review. Local operations share the existing writer exclusion. Refresh after publication. Layer comparisons use the read-only historical viewer.

## Conflict workflows

Shift+F4 opens the unmerged path navigator. Ordinary hunk staging stays separate from Stage Resolution. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Historical investigation

For [working attribution](blame.md), open History, press **I**, set the tracked path and press **W**. This compares disk with HEAD across both staged and unstaged changes.
