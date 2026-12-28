# Architecture

## Current boundaries

Cargo resolves one lockfile for two members. The binary depends on the library. The library has no dependency on GPUI, an executor or the binary.

- `crates/flux/src/main.rs` composes the application, registers actions and the native menu, opens one window and exits on last close. A GPUI global owns the session because preferences must survive destruction of the root view.
- `crates/flux/src/shell.rs` renders the empty state and sidebar from session state. Pointer and keyboard input share the same toggle function.
- `crates/flux-core/src/lib.rs` defines typed preferences and a small concrete storage adapter. Keeping them together avoids a separate infrastructure crate for one boolean. Only the adapter knows the disk format.

## Work and failure handling

The shell can paint before preferences load. GPUI's background executor does directory discovery and disk access. A foreground task applies the owned result, respecting clicks made while loading. App-scoped startup tasks are detached. There is no second event loop. Keep future view tasks scoped to their owners, with cancellation and generation checks for results from superseded requests.

Missing settings select defaults. Read failures emit warnings and disable saving for this session so corrupt data survives. On normal quit a worker replaces the setting using a temporary file in the same directory. GPUI 0.3 limits shutdown callbacks to 200 ms. Early exit before loading, slow disks and crashes can lose this preference. Multiple instances use last-writer-wins. This is unsuitable for repository transactions.

Use standard I/O errors at storage boundaries and structured tracing at the point of recovery. Window creation failures log and request quit. Add domain errors when callers need distinct recovery actions.

## Growth plan

Introduce modules when features arrive. Split into crates when sharing, build cost or dependency isolation warrants it.

- Put repository identity, worktree state and operation coordination in the core. Define narrow ports there as callers emerge. Wire Git, filesystem watchers, cache and credential adapters at application startup. Batch watcher events and reconcile against disk.
- Start Git reads with [gix](https://docs.rs/gix/0.91.0/gix/) 0.91.0 (evaluated, MIT OR Apache-2.0, Rust 1.95 minimum). Recheck versions and feature flags at adoption. Use worker-local repository handles and owned summaries. Isolate standard Git command execution for compatibility gaps. Test parity on real fixtures, including linked worktrees and non-UTF-8 paths.
- Build diff, merge and history/graph computations over explicit inputs. Bound CPU work and caches. Serialize mutations against shared repository resources and define durable recovery before performing writes.
- Keep authentication and hosting optional. Use OS credential stores. Future CLI and agent entry points should reuse application operations without a window. Share visual components within the GPUI layer.

## Reference decisions

[Zed](https://github.com/zed-industries/zed/blob/main/crates/zed/src/main.rs) illustrates composing services at startup. [GPUI](https://github.com/zed-industries/gpui) is evolving independently. Pin the Apache-2.0 platform and UI packages together and check published examples when upgrading. Runtime Metal compilation removes the offline shader compiler dependency at a potential startup cost. Test Linux input fairness and EGL error handling before release given upstream's [optional patches](https://docs.rs/crate/gpui/0.3.0/source/README.md).

[GitUI](https://github.com/gitui-org/gitui/tree/HEAD/asyncgit) separates asynchronous Git work from input. [GitHub Desktop](https://github.com/desktop/desktop/blob/HEAD/app/src/lib/git/core.ts) centralizes process errors. [rgitui](https://github.com/noahbclarkson/rgitui/blob/HEAD/Cargo.toml) demonstrates how GPUI, Git and graph modules can grow independently. Flux currently needs only the shell and preference boundary.

Flux source is MIT. Dependency licenses remain separate. Include applicable licenses and notices with distributions and audit the resolved target-specific tree before packaging.
