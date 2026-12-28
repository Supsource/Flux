# Roadmap

1. **Foundation (implemented)** — native shell, application lifecycle, local preferences, tracing and workspace checks.
2. **Design system (implemented)** — shared controls and tokens, live themes, appearance settings, resizable shell, command palette, interaction tests and development gallery.
3. **Read-only repositories (next)** — validate local repositories, compare gix with Git fixtures, add status and cancellable refresh. Measure startup, memory and interaction latency on large working trees.
4. **Inspection (planned)** — introduce diffs, history, commit graph, filesystem monitoring and bounded caches.
5. **Safe writes (planned)** — establish locking, failure recovery and worktree coordination before staging, commits, branches and merges.
6. **Remote workflows (planned)** — credential stores, fetch and push, then optional provider integrations. Evaluate CLI and agent clients against stable core APIs.

Later milestones are provisional. Each needs correctness tests and native platform checks before release.
