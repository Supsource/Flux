# Read-only diff engine

`flux_git::diff` lives alongside the repository trust and status code. The public API has no GPUI dependency. Read [Git engine](git-engine.md) for discovery, ownership, configuration isolation and watcher limits. See [Working changes](working-changes.md) for the controls.

## Calling the engine

On a worker, open a Repository and take a full Snapshot. Select a native path from its sorted FileStatus list. Construct `Request::new(&snapshot, path, comparison, ignore_space)` and call `repo.compare(&snapshot, request, &cancel)`. Invalid identity, generation, stale HEAD and absent status rows are rejected. Summary-only and bare snapshots cannot supply rows. Refresh after a race. Cancellation uses the same shared Cancel as inspection.

`ComparisonResult` contains the request, two Metadata records, the independent index and worktree change kinds, and a Body. Metadata carries endpoint, native path, optional Git ID, mode and byte length. An absent mode distinguishes a missing side from an existing empty file in a resolved comparison. Conflict bypasses resolution. Limit, unavailable, encoding, binary, image, submodule and conflict states do not fabricate text counts.

| Comparison | Original | Modified |
| --- | --- | --- |
| Staged | HEAD tree | Stage-zero index |
| Unstaged | Stage-zero index | Worktree |
| Combined | HEAD tree | Worktree |

Combined reads both endpoints directly. An edit reversed on disk can have two nonempty intermediate diffs and an empty combined result. Unborn HEAD, additions, intent-to-add index entries and deletions use empty bytes for absent sides. Renames and detected copies read the original HEAD path and the destination index or disk path. The default status pass detects staged renames. Copy detection requires explicit engine options. Unstaged moves remain separate deletion and untracked rows.

## Backend and semantics

Gitoxide 0.91 resolves local objects and the index. We inspect object headers and file sizes before loading preview bytes. We use raw worktree bytes, including CRLF, without clean/smudge, external drivers, textconv, LFS downloads or automatic attribute conversions. This deliberately exposes possible differences from [Git diff](https://git-scm.com/docs/git-diff) on converted checkouts. Attributes such as -diff do not override preview classification. Standard Git supplies isolated fixtures, differential checks and a benchmark reference. Production comparisons need no Git process.

Unix opens path components relative to directory descriptors with no-follow flags. A final symlink contributes its link target bytes. Special files are refused. Windows rejects reparse points and checks canonical containment. Its executable mode reporting is limited. Explicit editor and file-manager actions separately require a regular file and revalidate paths. No path check guarantees stability across a later OS handoff. Flux never invokes an arbitrary repository command. Treat local editors as a separate trust boundary.

Gitlinks report commit IDs when available from the index and submodule status. No initialization, recursive comparison or remote lookup occurs. Conflicts remain unmerged and expose no synthesized base. Recognized LFS pointers stay text. A missing object can produce Unavailable or an inspection error earlier in discovery. There is no partial-clone repair. Sparse checkouts, alternate object stores, unusual path aliases, simultaneous writers and malformed repository metadata remain limitations. Size budgets cover previews, not every allocation inside object storage or repository inspection.

## Text and projection

`compute(before, after, ignore_space, &cancel)` works on owned byte vectors independently of Git. Recognized raster signatures take the image path. NUL or a high count of control bytes triggers binary presentation. Invalid UTF-8 falls back to metadata. There is no lossy source decoding. Classification is heuristic.

`Text` retains both Source buffers, start offsets, addition and removal totals, an internal edit script and two sets of absolute UTF-8 intraline ranges. Line and offset APIs use zero-based valid indices. Headers and clipboard references use conventional one-based numbering with special handling for empty hunk ranges.

- [gix-imara-diff 0.3.4](https://docs.rs/gix-imara-diff/0.3.4/) exposes the histogram algorithm, interned inputs, line postprocessing and hunk ranges directly. It shares Gitoxide's dependency. This avoids parsing patches and preserves source offsets. Hunk placement can differ from Git.
- Lines include their terminators. Ignoring whitespace normalizes comparison tokens by removing Unicode whitespace except LF. The original bytes remain available for copying. Whitespace-only lines still occupy a line.
- For replacement runs up to 128 lines per side, pair lines in order and run Myers on extended grapheme clusters. Skip pairs above 1,024 combined bytes and stop at a 128 KiB pair budget. Suppress highlighting when edit cost exceeds 75 percent of combined graphemes. This heuristic can miss a better alignment in reordered blocks.
- `Text::rows(split, context, &expanded)` generates Header, Gap and Line records. Overlapping context merges adjacent hunks. A gap key is the old-side start of the unchanged run. Full context uses usize::MAX. Split rows carry independent optional line indices. Inline rows place deletions before additions.
- `syntax::highlight` uses bundled [Tree-sitter](https://docs.rs/tree-sitter-highlight/0.27.3/) grammars and fixed highlight queries for Rust, JavaScript/JSX, Python and JSON. Parse each complete side independently after the initial diff. Map spans to semantic tones. Unknown extensions, excessive inputs and failed queries stay plain. No injected languages, plugins or code execution.

## Limits and scheduling

| Resource | Policy |
| --- | --- |
| Each endpoint | 4 MiB, 80,000 lines, 16 KiB per line including terminator |
| Highlighting | 192 KiB and 30,000 spans per side |
| Images | PNG, JPEG, WebP, GIF and BMP, first frame, at most 4,096 per axis and 4,194,304 pixels per side |
| Decoder | 48 MiB allocation setting per decode, subject to codec support, plus independent dimensions and encoded byte checks |
| Presentation | Stop adding logical lines at 200,000 visual rows, finishing the last wrapped line. Keep up to 10,000 hits |
| Retention | One active comparison, its projection, two span lists and at most two image surfaces |

The image crate decodes into RGBA. The desktop prepares BGRA for GPUI and releases old image resources on eviction. Malformed or excessive images fall back to metadata. SVG and external resource loading are excluded.

A cancellable path-filter job prepares the navigator. One comparison pipeline runs at a time with one replaceable pending request. Every new request advances an epoch. A stale comparison, layout or syntax pass cannot publish. The active document key includes repository identity, snapshot generation, native path, comparison and whitespace normalization. Mode, context, wrapping, theme and search do not require rereading Git content. New snapshots invalidate even matching paths. Switching tabs evicts the document and keeps navigation state. There is no timestamp-only lookup or cross-generation reuse.

Reads check cancellation and file length and modification time for obvious races. HEAD is checked before and after endpoint reads. The index and disk are not a transactional snapshot. An external write can be visible only after the monitor or manual refresh. Cancellation is cooperative. An in-progress library diff, blob inflation or decode may finish before the latest request starts. See [measurements](benchmarks.md).

## Licensing

The workspace remains MIT. gix-imara-diff is Apache-2.0. image 0.25.10 is MIT or Apache-2.0. Tree-sitter and tree-sitter-highlight 0.27.3, tree-sitter-rust 0.24.2, tree-sitter-javascript and tree-sitter-python 0.25.0 and tree-sitter-json 0.24.8 are MIT. Existing rustix and unicode-segmentation dependencies supply filesystem operations and grapheme boundaries. Preserve upstream notices and applicable licenses when redistributing, including native grammar and transitive codec dependencies. No external icon, font or executable asset was added.

## Mutation consumers

Each loaded side records a digest where available. [Partial staging](staging.md) rechecks exact text and modes with a new comparison and addresses changed source lines by side and zero-based index. The comparison API itself remains read-only. Ignore-space and combined projections cannot authorize a partial write.

## Commit endpoints

[Branch comparison](branch-comparison.md) loads immutable blob pairs with Endpoint::Commit. The branch worker owns endpoint selection and mode metadata. Both paths feed the existing bounded compute, image and syntax layers. No worktree or index bytes supply a commit endpoint.

## [Commit history](history.md)

History supplies FileComparison through the same virtualized viewer. Raw tree comparisons use NUL-delimited paths, full IDs and modes. Rename detection, external diffs and text conversion are disabled. A tree preview compares an empty side with one stored blob. Existing byte, binary, image and gitlink limits apply. [Example split view](screenshots/history-diff.png).

## Conflict workflows

The editor shares syntax analysis. Three-way candidates use supervised merge-file and exact matching against the current document instead of pairwise hunk offsets. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Historical investigation

[Blame](blame.md) shares the syntax highlighter. Attribution uses Git porcelain independently of the visual edit script. [Line queries](historical-analysis.md) return commits without changing diff endpoints.

## Pull request integration

The [hosted viewer](code-review.md) shares GPUI row semantics with local diffs. Its unified-patch parser verifies hunk and file counts. It cannot reconstruct omitted source or safely substitute a local edit script.
