# Flux

Flux is an open-source native Git desktop client in early development. The goal is a fast, local-first alternative to GitHub Desktop for macOS, Windows and Linux.

![Flux workspace](docs/screenshots/diff-split.png)

[Working changes](docs/working-changes.md) · [Diff engine](docs/diff-engine.md) · [Repository management and shortcuts](docs/repository-management.md) · [Dark appearance](docs/screenshots/workspace-tabs.png) · [Design system](docs/design-system.md)

## Run from source

Install [rustup](https://rustup.rs/) and the [native build prerequisites](docs/development.md). From the repository root, run

```sh
cargo build --workspace --locked
cargo run -p flux
```

Choose Open repository or pass a path with `cargo run -p flux -- "/path/to/repository"`. Nested paths work. Pass multiple paths to open multiple tabs. Closing a tab keeps its library entry. Removing the entry leaves files on disk. See [engine limitations](docs/git-engine.md) for ownership, filters and status differences.

Use Cmd on macOS or Ctrl on Windows and Linux with O to open, N to create, Shift+C to clone, P to switch, R to refresh or Shift+W to close. Right-click a sidebar entry to organize it. Use the command palette (Cmd/Ctrl+Shift+P) to toggle session restoration.

Review staged, unstaged or combined changes in inline and split views. Search unfolded lines with Cmd/Ctrl+F, navigate hunks with F7 and files with F8. Diff options include context, wrap, whitespace, syntax, source copying and opening a working file externally. Review is read-only. Staging, discard, commit and conflict resolution remain future work.

Install a maintained Git 2.30+ on PATH for cloning and the test suite. Inspection and local creation work without the Git executable. Never embed credentials in a clone URL.

Developers can run the isolated component gallery with `cargo run -p flux --features gallery` using the same workspace.

Flux uses Rust 2024 and GPUI 0.3.0. The [Git engine](docs/git-engine.md) uses Gitoxide 0.91.0. See the [benchmarks](docs/benchmarks.md). See the [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [contribution guide](CONTRIBUTING.md).

[MIT license](LICENSE)
