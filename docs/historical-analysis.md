# Historical analysis

History uses the same cancellable Catalog and paginated Cursor as ordinary commit inspection. Exact path keeps a spelling. Folder scopes to a directory including descendants. Neither establishes identity across renames. For a single file press **I** then **F**. Catalog::lineage runs [Git log](https://git-scm.com/docs/git-log) with --follow, 50% rename similarity, a rename limit of 256 and NUL-delimited name status. Inspect old and new names and open a revision with **O**. The first 256 rows are available. Large rename sets, copies, splits, merges, path reuse and shallow boundaries can hide or misidentify origins.

## History search

Use **/** in History. Query.content accepts three Content variants.

- **count:token** uses Occurrences and Git -S. It finds changes in the number of literal occurrences per file. Moving an occurrence within a file can leave the count unchanged.
- **changed:token** uses ChangedLines and Git -G with escaped regex metacharacters. It matches added or removed lines even when counts balance. See [Git pickaxe](https://git-scm.com/docs/git-diff). Both patterns accept up to 256 bytes without control characters. No arbitrary regular expressions.
- **lines:12-28:src/lib.rs** uses Lines and Git -L on one starting tip. Use a valid existing text range with one-based inclusive endpoints and at most 10,000 lines. Colons in filenames are unsupported. Results identify commits affecting the evolving range. Opening a commit shows ordinary history details.

Check the active scope and filters. Git simplification and merge diff rules affect inclusion. Filtered results do not assert direct graph edges. Load older pages before drawing conclusions. A partial page, cancellation, missing object, shallow boundary or exceeded budget cannot prove absence. Searches run locally without external diff programs or text conversion. Cost grows with reachable changes and blob sizes. Switching queries cancels obsolete jobs and generation checks reject late delivery. See [measurements](benchmarks.md), [line origins](blame.md) and [manual bisect](bisect.md).
