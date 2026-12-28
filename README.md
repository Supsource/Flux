# Flux

Flux is an open-source native Git desktop client in early development. The goal is a fast, local-first alternative to GitHub Desktop for macOS, Windows and Linux.

**Phase 2** delivers the desktop shell, Flux Light and Flux Dark, system appearance, command search, a resizable sidebar and persistent layout settings. Git operations are planned. Flux currently works without accounts, telemetry or a network connection.

![Flux Dark](docs/screenshots/app-dark.png)

[Flux Light](docs/screenshots/app-light.png) · [Design system](docs/design-system.md) · [Gallery](docs/screenshots/gallery-dark.png)

## Run from source

Install [rustup](https://rustup.rs/) and the [native build prerequisites](docs/development.md). From the repository root, run

```sh
cargo build --workspace --locked
cargo run -p flux
```

Drag the repository divider to resize. Open Appearance from the toolbar to change the theme or restore defaults. Closing the last window exits.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Search commands | Cmd+Shift+P | Ctrl+Shift+P |
| Appearance | Cmd+, | Ctrl+, |
| Toggle sidebar | Cmd+B | Ctrl+B |
| Quit | Cmd+Q | Ctrl+Q |

Developers can run the isolated component gallery with `cargo run -p flux --features gallery` using the same workspace.

Flux uses Rust 2024 and GPUI 0.3.0. Gitoxide and a Git CLI adapter are planned. See the [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [contribution guide](CONTRIBUTING.md).

[MIT license](LICENSE)
