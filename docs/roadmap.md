# Roadmap

1. **Foundation (implemented)** — native shell, application lifecycle, local preferences, tracing and workspace checks.
2. **Design system (implemented)** — shared controls and tokens, live themes, appearance settings, resizable shell, command palette, interaction tests and development gallery.
3. **Read-only repositories (implemented)** — local discovery, metadata and status, native monitoring, cancellable background refresh, isolated parity tests and [synthetic benchmarks](benchmarks.md).
4. **Inspection (proposed)** — validate platform and large-repository behavior, then develop read-only file selection and bounded diffs. History and graph navigation remain future work.
5. **Safe writes (planned)** — establish locking, failure recovery and worktree coordination before staging, commits, branches and merges.
6. **Remote workflows (planned)** — credential stores, fetch and push, then optional provider integrations. Evaluate CLI and agent clients against stable core APIs.

Later milestones are provisional. Each needs correctness tests and native platform checks before release.
