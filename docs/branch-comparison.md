# Branch comparison

Open **Shift+F2**. The initial target is HEAD. To change it, select a reference and choose **Set base**. Select a second reference and choose **Compare**. The source is the second selection. Use **View diff** to browse files and **Working changes** to return.

- Direct compares the target tree to the source tree, equivalent to Git diff A B. It includes differences on both sides.
- Relative compares the unique best common ancestor to the source, equivalent to Git diff A...B for one merge base. It excludes changes confined to the target.
- Commit counts and summaries always describe the symmetric difference. They remain the same when changing file semantics.

`Catalog::relation` and `Catalog::compare` resolve reviewed full references or exact commit IDs. The engine reuses remote left/right counts and asks Git for [all best merge bases](https://git-scm.com/docs/git-merge-base). It retains one relationship keyed by ordered commit IDs. Identical, already integrated, fast-forward, diverged, unrelated and multiple-base cases are distinct. Direct comparisons remain available for unrelated or multiple bases. Relative comparison and merge require one base. Shallow, grafted, partial and missing history can block analysis. No automatic downloads occur.

Git diff-tree supplies NUL-separated native paths, modes and blob IDs. External diffs, text conversion and rename detection are disabled. A rename can appear as removal plus addition. Summary pages use at most 40 commits with side, author, author date, subject and ID. `Comparison::page` verifies the endpoints. Large offsets can require more traversal. File lists and commit output share supervisor limits.

`Comparison::file` checks refs, reads the selected blobs with Gitoxide and calls the existing bounded diff engine. Added and deleted sides compare against empty data. Submodule, binary, image and oversized content follow the shared viewer. Per-file line totals are computed on demand. Repository-wide line totals are not precomputed. Inline and split presentation, syntax, search, expansion and hunk navigation reuse the working viewer. Staging, restoration, composition and external file actions are unavailable. The active comparison is discarded on relevant refresh or tab change. No history or diff is written to the profile.

[Summary](screenshots/branch-compare.png) · [Inline](screenshots/branch-inline.png) · [Split](screenshots/branch-split.png)

## [Commit history](history.md)

Pin a base in Actions and choose the other commit. Direct and relative modes reuse Catalog::compare. Comparison keeps branch relationship and commit pages separate from FileComparison, which is also used by historical parent changes and single-object previews. This avoids inventing ancestry counts for file inspection.

## Pull request integration

Hosted creation uses a provider comparison of two resolved GitHub tips. [Review patches](code-review.md) retain GitHub coordinates, independent of the local comparison mode.

## [Local stacks](stacked-branches.md)

Compare parent chooses the previous member or the external base for the first member. Compare base always uses the external base. Both reuse the existing committed comparison and diff.
