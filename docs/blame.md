# Inspect line origins

In **F3** History select a commit and press **I**. Use a repository-relative file path. **H** annotates the historical version. **W** uses a tracked working file against HEAD, including local changes regardless of staging. A line marked uncommitted has no commit ID. Attribution describes Git's selected origin under the current options. It cannot establish verified authorship.

Use arrows to select a row, **/** to focus search, Escape to leave the field and **N** for the next literal match. **Enter** inspects the commit, **O** opens its original file and **P** uses Git's previous commit and path when available. Previous opens a file version without guessing a corresponding line. **L** starts a historical line query. Compact grouping reduces repeated labels for consecutive origins. Virtualized GPUI rows reuse syntax spans computed on the worker.

Catalog::blame obtains immutable regular file data through the object layer. Working mode checks the snapshot and file around the read and pipes bytes to [Git blame](https://git-scm.com/docs/git-blame) with --contents -. The supervised line-porcelain parser checks source bytes and records original numbers, paths, summaries, author times, boundaries and optional previous origins. Options select -w for whitespace, -M for movement and -C for cross-file copies. These heuristic settings can change attribution and raise cost. Shallow history may truncate attribution.

Limits are 1 MiB, UTF-8 text, 20,000 lines and 8,192 bytes per line, plus supervised output limits. Binary files, unsupported quoted paths, executable conversions and missing objects can prevent analysis. No index-only view or automatic fetch. BlameCache retains up to three small immutable results per investigation, scoped by catalog, ID, path and options. Working, shallow and files above 4,096 lines or 192 KiB bypass retention.

## Pull request integration

A pull comment refers to a provider patch position. It is not evidence of authorship. Local blame requires a separately available file and commit.
