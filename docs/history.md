# Commit history

Use **History**, F3, the Repository menu or the command palette in an open repository. F3 returns to working changes. In a historical diff, **History** returns to the selection. A bare repository has no working files.

![History with a merge selected](screenshots/history-dark.png)

## Navigation

The scope control cycles through HEAD, local branches, local plus remote-tracking branches, all supported refs including HEAD, and tags. The next click from a specific tip returns to HEAD. All parents and First parent change traversal. Graph and List change presentation. Drag the divider to size the inspector. The registry retains these last two presentation settings. No commit pages are persisted.

Click a row or use Up, Down, Home or End within loaded rows. Enter opens the first changed file. Page Down requests older commits. H starts at HEAD. P follows the first available parent ID. Select another parent ID in the inspector to start there, or use its **Base** control to change the diff without moving. Child links cover only loaded rows. **Back** restores a previous query. Right-click a row or press Space for actions in the inspector. Escape returns to the summary. In a historical diff Escape closes viewer options or search first, then returns to history.

Press / to search and Enter to apply. Each submission replaces the previous filter. Reset restores HEAD. Explicit tips start a new walk, so the selected commit can be outside the prior history. Git expressions such as HEAD~2 are not accepted.

| Input | Meaning |
|---|---|
| ordinary text, or `case:Fix` | Fixed-string message search including the body, case-insensitive by default |
| `loaded:fix` | Search retained IDs, subjects, authors and emails only. Next and Previous or N and B cycle through the counted matches |
| `id:abcdef12` | Jump by unambiguous 4–64 digit hexadecimal commit ID |
| `branch:main`, `tag:v1`, `ref:refs/remotes/origin/main` | Begin at an exact catalog tip |
| `tags:v1` | History reachable from local commit tags whose names contain v1 |
| `author:example.org` | Git author header including email |
| `merges`, `linear` | Only merges or only non-merges |
| `since:2025-01-01`, `until:2025-02-01`, `date:2025-01-01..2025-02-01` | Git commit date filters. Supply explicit times and zones for precise boundaries |
| `path:src/lib.rs` | Literal repository-relative path in the selected scope |

Scope searches walk beyond the loaded window on a worker. Counts describe rows delivered so far. Load older continues the same walk. There is no regular-expression mode. Search results use list presentation to avoid misleading edges. The query field is an editor and can contain a previous expression after navigation. The scope control and filter line describe the applied traversal.

## Reading a commit

The inspector shows author and committer, the commit date when different, a bounded message preview, refs, parents, changed paths and signature header presence. Copy ID uses the full ID. Actions can copy the full decoded message. Commit signatures are **unverified**. The raw object reader uses lossy UTF-8 for display. Malformed or oversized objects can fail inspection.

Select a changed file for a read-only [diff](diff-engine.md). The default base is the first parent. A true root uses the empty tree. A missing parent is an unavailable comparison. The first 100 paths are shown in the inspector and the diff navigation lists the remaining files. **Pin comparison base** on one commit, select another, and use direct or merge-base comparison. Without a pin the base is HEAD. Relative comparison requires one merge base. A pin lives only in the active history session.

**Browse tree** reads one directory at a time. Tree root returns to the top. A blob opens as a comparison with empty content. Existing viewer options copy paths and supported text. Symlinks display their stored bytes and gitlinks remain submodule entries. Flux never follows them into local files. Each directory is limited to 20,000 entries and the inspector exposes its first 256. There is no recursive preload.

The clock icon in Working Changes, a historical file list or a historical directory starts path history. Working Changes starts from HEAD. Historical paths retain the current scope. Git applies path history simplification. A deleted file can be found by its old path. Exact path disables rename following because similarity is heuristic and merge paths can have different origins. Search each known spelling separately. File history accepts UTF-8 paths. Raw Git path parsing preserves native paths elsewhere.

## Engine and lifetime

The synchronous worker API lives in `flux_git::history` and extends `branches::Catalog`. Inspect an owned snapshot, call `Arc<Catalog>::walk(&Query, &Cancel)`, then call `walk.cursor.page(128)` until `more()` becomes false. An exact page boundary can require one final empty read. Walk owns a decoration map keyed by immutable commit ID and a cursor. Row contains the full and Git-abbreviated identities, ordered traversal parents, author, email, authored and committed dates, subject and optional [graph node](commit-graph.md). Catalog exposes jump, detail, changes, directory, preview_file, compare and [tag](tags.md).

Gitoxide supplies repository identity, snapshot metadata, bounded raw commit and tag reads and historical blob loading. Supervised Git 2.39+ supplies object disambiguation, tag peeling, topology, fixed-string filtering, tree listings and raw NUL-delimited tree changes. This keeps Git's [revision ordering](https://git-scm.com/docs/git-rev-list) and [path simplification](https://git-scm.com/docs/git-log) together. The immutable sorted tip set goes to one Git process through a private file on stdin. No offset walk or full output capture occurs. The supervisor backpressures stdout and checks cancellation and a 180-second active page deadline. A paused walk can keep Git and its internal revision state resident. A command failure terminates that cursor. Reset starts a new walk.

The desktop requests 128 rows at a time, retaining up to 2,048. Older requests evict the earliest 128. Restart the scope to return to evicted rows. There are at most 32 previous queries, eight small selection results per walk and 16 parked worktree query/ID pairs. Cache entries require a successful comparison under 512 files and a message under 64 KiB. These are count limits, not an RSS guarantee. Only active history keeps a walker. Tab changes drop the cursor and clear details. On return or metadata refresh the selection is restored if it is on the first page. Work is cancelled and late generations discarded. A changed HEAD or refs invalidates the walk. Unchanged refs allow an immutable diff to remain open across ordinary refreshes.

## Limits

The catalog currently supports SHA-1 and limited SHA-256 reads with UTF-8 reference names. Partial clones, grafts, unsupported ref storage and sparse configurations are restricted. No implicit fetch occurs. A shallow boundary may have fewer traversal parents than the original object. Missing objects or an incomplete walk can return an error. Author and subject fields are capped at 384 characters, raw commit and tag reads at 1 MiB and parent count at 128. Catalog and tree output also have independent subprocess limits. Git's own topology computation can delay the first page substantially. See [measurements](benchmarks.md#phase-9).

The interaction design draws on [GitHub Desktop history](https://docs.github.com/en/desktop/making-changes-in-a-branch/viewing-the-branch-history-in-github-desktop), [VS Code file and repository history](https://code.visualstudio.com/docs/sourcecontrol/history) and [GitLens graph navigation](https://help.gitkraken.com/gitlens/gl-commit-graph/). The implementation uses the existing Rust and GPUI dependencies. No third-party graph code or assets were imported.

## Palette

The command palette exposes Open history and Open working changes according to the active view. In history, search for Jump to commit by ID, Jump to HEAD, Select next commit, Select previous commit, Navigate to first parent, Focus commit graph, Focus commit details, Focus historical changed files, Copy selected commit ID, Pin selected commit as comparison base, Compare selected commit with HEAD or Refresh history. Branch and tag commands open forms. Open selected file history uses the viewer's current path. Commands depend on an available selection and repository state.

## [Advanced local operations](advanced-operations.md)

Space opens commit actions. Queue order controls replay. Shift+F3 opens the virtualized stash and reflog workspace. Show in graph starts a walk from the selected object. Search is limited to loaded entries.

## Conflict workflows

A reviewed single conflicting cherry-pick or revert can enter the editor. The source remains pinned to its commit ID. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Select the oldest included row and press R or use the Space menu. A saved checkpoint takes precedence. Review the full mapping before publication. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

Press **I** for [blame](blame.md) and optional rename following. Use [content queries](historical-analysis.md) in search. **G** opens [manual bisect](bisect.md).

## Pull request integration

The hosted Commits tab displays provider IDs and messages. Use a known local SHA separately in History. No missing object is fetched implicitly.

## Hosted run navigation

A [run](github-actions.md) can open its full head SHA in history when the active repository has a matching saved hosting link. Missing objects are not fetched.

## Linked worktrees

New worktree here pins the selected commit. Immutable commit previews can reuse a per-window CommitCache of 32 entries up to 64 KiB each. The key includes the canonical common Git directory and full object ID. Insertions verify the object hash and hits recheck the object header. Tag annotations and file comparisons are resolved independently. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Find stack at this tip selects the first matching current member tip. Sharing a tip does not establish identity or membership.
