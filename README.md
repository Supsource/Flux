# Flux

Flux is an open-source native Git desktop client in early development. The goal is a fast, local-first alternative to GitHub Desktop for macOS, Windows and Linux.

## Run from source

Install [rustup](https://rustup.rs/) and the [native build prerequisites](docs/development.md). From the repository root, run

```sh
cargo build --workspace --locked
cargo run -p flux
```

Developers can run the isolated component gallery with `cargo run -p flux --features gallery` using the same workspace.

Flux uses Rust 2024 and GPUI 0.3.0. Gitoxide and a Git CLI adapter are planned. See the [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [contribution guide](CONTRIBUTING.md).

[MIT license](LICENSE)
