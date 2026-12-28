# Flux

Flux is an open-source native Git desktop client in early development. The goal is a fast, local-first alternative to GitHub Desktop for macOS, Windows and Linux.

## Run from source

Install [rustup](https://rustup.rs/) and the [native build prerequisites](docs/development.md). From the repository root, run

```sh
cargo build --workspace --locked
cargo run -p flux
```

Choose Open repository or pass a path with `cargo run -p flux -- "/path/to/repository"`. Nested paths work. The repository is forgotten on close. See [engine limitations](docs/git-engine.md) for ownership, filters and status differences.

Repository shortcuts: open (Cmd+O / Ctrl+O), refresh (Cmd+R / Ctrl+R), close (Cmd+Shift+W / Ctrl+Shift+W). Closing the last window exits.

Developers can run the isolated component gallery with `cargo run -p flux --features gallery` using the same workspace.

Flux uses Rust 2024 and GPUI 0.3.0. The [Git engine](docs/git-engine.md) uses Gitoxide 0.91.0. See the [benchmarks](docs/benchmarks.md). See the [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [contribution guide](CONTRIBUTING.md).

[MIT license](LICENSE)
