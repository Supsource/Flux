# Roadmap

1. **Foundation (current)** — native shell, application lifecycle, local preferences, tracing and workspace checks.
2. **Design system (next)** — establish typography, spacing, color and theme tokens. Exercise reusable controls, focus, accessibility, contrast and keyboard navigation in the shell.
3. **Read-only repositories (planned)** — validate local repositories, compare gix with Git fixtures, add status and cancellable refresh. Measure startup, memory and interaction latency on large working trees.
4. **Inspection (planned)** — introduce diffs, history, commit graph, filesystem monitoring and bounded caches.
5. **Safe writes (planned)** — establish locking, failure recovery and worktree coordination before staging, commits, branches and merges.
6. **Remote workflows (planned)** — credential stores, fetch and push, then optional provider integrations. Evaluate CLI and agent clients against stable core APIs.

Later milestones are provisional. Each needs correctness tests and native platform checks before release.
