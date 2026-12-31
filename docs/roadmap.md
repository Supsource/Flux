# Roadmap

1. **Foundation (implemented)** — native shell, application lifecycle, local preferences, tracing and workspace checks.
2. **Design system (implemented)** — shared controls and tokens, live themes, appearance settings, resizable shell, command palette, interaction tests and development gallery.
3. **Read-only repositories (implemented)** — local discovery, metadata and status, native monitoring, cancellable background refresh, isolated parity tests and [synthetic benchmarks](benchmarks.md).
4. **Repository management (implemented)** — local library, tabs, session restoration, create and clone, switching and relocation.
5. **Working changes (implemented)** — [read-only file navigation](working-changes.md), staged, unstaged and combined comparisons, virtualized inline and split text, syntax, search and bounded image previews.
6. **Local writes (implemented subset)** — [staging](staging.md), [commits](commits.md), guarded undo and [single-file recovery](repository-mutations.md). Broader conversion support, Windows restoration, hook trust and signing remain open.
7. **7A reliability (implemented subset)** — [Git supervision](process-supervision.md), persistent drafts, single-writer profile, index and ref revalidation, conversion parity and cross-platform CI. [Compatibility](compatibility.md) records open validation work.
8. **7B authentication (implemented subset)** — [device flow, account links and discovery](authentication.md), OS vault adapters and Unix clone helper. Finish live registration tests, desktop OS validation and Windows transport before release.
9. **7C remote workflows (implemented subset)** — [remote configuration and synchronization](remote-operations.md), explicit fetch, fast-forward pull, publication, push, reviewed leases and reconciliation. Windows account transport, hosted authorization testing and further platform checks remain open.

10. **8 branches (implemented subset)** — [branch management](branches.md), persistent remote verification, [comparison](branch-comparison.md) and [reviewed local merges](merging.md). Forced deletion, dirty checkout, arbitrary strategies and manual resolution remain outside this subset.
11. **9 history (implemented subset)** — [paginated traversal and inspection](history.md), [graph navigation](commit-graph.md), historical files, merge parents, commit comparison and [local tags](tags.md). Large-walk startup, nested tags, broader SHA-256 support, rename heuristics and broader platform validation remain open.

12. **10A advanced operations (implemented subset)** — [stash layers](stashes.md), [reviewed replay and soft or mixed reset](advanced-operations.md), local [reflog and recovery](recovery.md). Unified receipts across older operations, broader stash stacks, richer previews, interruption testing and additional platforms remain open.

13. **10B conflict resolution (implemented subset)** — [merge editor](merge-editor.md), bounded publication and [single-operation recovery](interrupted-operations.md). Broader structural resolution and interruption reconciliation remain open.
14. **10C [interactive rebase](interactive-rebase.md) (implemented subset)** — private linear replay, visual editing, explicit [session checkpoints](rebase-sessions.md), repeated text stops and protected publication. Content editing, splitting and external sequencer control remain unsupported.

15. **10D historical analysis (implemented subset)** — [manual bisect](bisect.md), [blame](blame.md), [rename following, ranges and literal pickaxe](historical-analysis.md). Automatic session discovery, broader history support and platform validation remain open.
16. **12A [GitHub platform](github-integration.md) (implemented subset)** — per-account discovery, historical remote identities, clone review and [personal creation and public forks](github-publication.md). Live registration, private transfers, hosted writes and cross-platform tests remain release gates.
17. **12B [pull requests](pull-requests.md) (implemented subset)** — REST discovery, same-repository creation, [reviews](code-review.md), close, reopen and [merge commit](pull-request-merging.md). Live verification, queue support, thread resolution, local checkout and pending reviews remain open.

18. **12C [collaboration](collaboration.md) (implemented subset)** — [issues](issues.md), [discussions](discussions.md), drafts, local associations and [browser notifications](notifications.md). Live verification, richer search, templates, relationships, reactions, deeper threads and recovery tooling remain open.

19. **12D hosted delivery (implemented subset)** — [Actions](github-actions.md), [job logs](workflow-logs.md), [draft releases and assets](releases.md) and [read-only settings](repository-settings.md). Native dispatch, extended transfer support, live authorization and multi-platform evidence remain open.

20. **13A [worktrees](worktrees.md) and [parallel development](parallel-development.md) (implemented subset)** — local families, explicit registration, switching, guarded lifecycle, limited repair and shared commit previews. Broader recovery, platform checks, editor support and hosted workflow validation remain open.

21. **13B [local stacks](stacked-branches.md) (implemented subset)** — explicit chains, comparisons, guarded [restacking](restacking.md), recovery branches and checkpoints. Broader replay support and multi-platform evidence remain open.

22. **13C [stacked pull requests](stacked-pull-requests.md) (implemented subset)** — reviewed same-repository steps, [synchronization](stack-synchronization.md) and local receipt archival. Live authorization, larger-scale validation and automated reconciliation of complex merges remain open.

23. **14 [Production readiness](production-readiness.md) (in progress)** — reduce repeated Git work, block stale hosted decisions and expand release validation across configurations.

Later milestones are provisional. Each needs correctness tests and native platform checks before release.
