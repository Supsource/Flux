# Flux

Flux is a native Git client for macOS, Windows, and Linux, built with Rust and GPUI. You can review changes, stage individual lines, and explore commit history offline. No account required.

![Flux showing the commit graph and history in dark mode](docs/screenshots/history-dark.png)

**Development status** — Flux is in early development. The desktop app has been tested on Apple Silicon Macs. Windows and Linux still need native testing. Try history rewrites in a disposable clone first.

## Run from source

Install [rustup](https://rustup.rs/), Git 2.39 or newer, and the [build dependencies for your platform](docs/development.md#native-prerequisites). From the root of the Flux checkout, run

```sh
cargo run --locked -p flux
```

Choose **Open repository** or pass a path on the command line. Multiple paths open in separate tabs.

```sh
cargo run --locked -p flux -- ~/projects/api ~/projects/web
```

## Working in Flux

Open the command palette with **Cmd+Shift+P** on macOS or **Ctrl+Shift+P** on Windows and Linux.

| Task | Where to start |
| --- | --- |
| Review a change | Open a file in [Working Changes](docs/working-changes.md). Switch between inline and split diffs, then press **F5** to [stage a hunk](docs/staging.md). |
| Find a commit | Press **F3** for [History](docs/history.md), **/** to search, and **Enter** to inspect the diff. |
| Compare branches | Press **Shift+F2**, [set a base](docs/branch-comparison.md), then select the branch to compare. |
| Work on two branches at once | Press **Shift+F11** to create a [linked worktree](docs/worktrees.md). Switch checkouts with **F11**. |
| Split a feature across branches | Press **F1** to define a [branch stack](docs/stacked-branches.md) and [preview a restack](docs/restacking.md) before moving any branches. |

Local writes currently require a supported SHA-1 repository. Read [what Flux can recover](docs/recovery.md) before rewriting history.

### GitHub preview

Open **Accounts** from the command palette to [connect GitHub](docs/github-integration.md). Flux supports [pull request reviews](docs/code-review.md), [stacked pull requests](docs/stacked-pull-requests.md), [issues](docs/issues.md), and [Actions](docs/github-actions.md).

Testing so far uses simulated GitHub responses. [Live authorization](docs/github-app-setup.md) still needs verification. Some [cached conversations and drafts](docs/collaboration.md) are stored locally in plaintext.

## How Flux is built

The desktop app runs Git and network operations on background workers. Only the app and its UI library depend on GPUI. Arrows show dependencies between Rust crates.

```mermaid
flowchart TD
    app["flux<br/>Desktop app"] --> ui["flux-ui<br/>GPUI components"]
    app --> auth["flux-auth<br/>Accounts and GitHub"]
    app --> git["flux-git<br/>Gitoxide and Git CLI"]
    app --> core["flux-core<br/>Settings and local storage"]
    auth --> git
    auth --> core
```

## Contributing

Start with the [contribution guide](CONTRIBUTING.md) and [development setup](docs/development.md). The [architecture guide](docs/architecture.md) explains the crate boundaries, and the [roadmap](docs/roadmap.md) tracks ongoing work.

```sh
cargo test --workspace --locked
```

Flux is available under the [MIT license](LICENSE).
