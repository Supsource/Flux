# Working on Flux

Read README.md, docs/architecture.md and docs/development.md before changing boundaries. Check the current request against docs/roadmap.md. Finish only the requested increment. Leave unrelated edits intact.

## Invariants

- Build native Rust with GPUI. Keep support for macOS, Windows and Linux. No web frontend, mandatory account, cloud dependency or telemetry.
- Keep GPUI types in the desktop crate. Express application decisions in framework-independent Rust. Keep filesystem, process, network and credential handling behind narrow operations. Extract crates when a real consumer needs a boundary.
- Keep render and input paths cheap. Use GPUI background tasks for I/O and CPU work, then return owned results to the foreground. Use weak entity handles for view-scoped work. Cancel stale jobs and reject late results. Bound parallelism and retain task handles when cancellation matters.
- Favor gix for future Git reads. Verify semantics with standard Git. Isolate CLI fallback, pass arguments directly, check exit status and preserve non-UTF-8 paths. Never log secrets, tokens, remote URLs or file contents.
- Protect the working tree, index, refs and untracked files. Never discard changes implicitly. Serialize conflicting writes, recheck state before mutation and design recovery before shipping destructive actions. Never test writes in the contributor's repository.
- Use Path and PathBuf, platform directories and safe replacement of settings. Preserve invalid or newer data. Keep secrets out of preferences.
- Prefer explicit ownership, typed errors and structured tracing. Handle recoverable errors without unwrap or expect. Avoid unsafe code, warning suppressions, speculative interfaces, fake data and inert controls.
- Use workspace dependencies and commit Cargo.lock. Verify version-specific APIs, native build requirements and redistribution terms before upgrades. Keep Flux MIT. Respect upstream licenses.

## Before handing off

Add focused tests for behavior and failure cases. Use isolated temporary directories. Run all five commands in docs/development.md. Launch the real app after UI or lifecycle changes, exercise input, resize and shutdown, and check logs. Report actual results, skipped platforms and remaining risks. Update docs when behavior or workflows change. Label future work clearly.
