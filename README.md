# Flux

Flux is an open-source native Git desktop client in early development. The goal is a fast, local-first alternative to GitHub Desktop for macOS, Windows and Linux.

**Phase 1** provides a resizable desktop window, an empty repository sidebar and a persistent sidebar preference. Flux cannot open or change repositories yet. No sign-in, network service or telemetry is required.

## Run from source

Install [rustup](https://rustup.rs/) and the [native build prerequisites](docs/development.md). From the repository root, run

```sh
cargo build --workspace --locked
cargo run -p flux
```

Click the sidebar control or press Cmd+B on macOS or Ctrl+B elsewhere. Quit with Cmd+Q or Ctrl+Q. Closing the last window also exits.

Flux uses Rust 2024 and GPUI 0.3.0. Gitoxide and a Git CLI adapter are planned. See the [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [contribution guide](CONTRIBUTING.md).

[MIT license](LICENSE)
