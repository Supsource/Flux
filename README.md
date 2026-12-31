# Flux

Flux is an open-source native Git desktop client in early development. The goal is a fast, local-first alternative to GitHub Desktop for macOS, Windows and Linux.

Use **F1** to manage [local branch stacks](docs/stacked-branches.md) or **Shift F1** to navigate them. Review [private restacks](docs/restacking.md) before changing any refs. Affected branches must be checked out nowhere. No automatic push.

Use **F11** to switch [worktrees](docs/worktrees.md) or **Shift F11** to inspect a family, create a checkout, review a move, lock, repair or remove an eligible clean linked worktree. See [parallel development and native screenshots](docs/parallel-development.md). Worktree management requires Git 2.39 or later.

From a verified GitHub repository overview open [Actions](docs/github-actions.md), [Releases](docs/releases.md) or [Repository settings](docs/repository-settings.md). Inspect attempts, search bounded [job logs](docs/workflow-logs.md), review reruns and prepare releases. Local release drafts are plaintext. GitHub integration remains a preview with simulated provider coverage. Local Git works independently.

Choose **Pull requests** in a GitHub repository overview for [discovery and creation](docs/pull-requests.md), [code review](docs/code-review.md) and [guarded merge](docs/pull-request-merging.md). Hosted actions have only been tested with simulated provider responses.

Open **Accounts** in the command palette for optional [GitHub discovery and repository links](docs/github-integration.md), [creation and public forks](docs/github-publication.md). [App registration and live validation](docs/github-app-setup.md) remain release requirements. Local Git works offline.

In History (**F3**), press **I** for [line origins](docs/blame.md) and [file history](docs/historical-analysis.md), or **G** for a [manual bisect](docs/bisect.md). Reopen the same worktree and press **F3**, **G** to recover a saved investigation.

In History, select the oldest included commit and press **R** for [interactive rebase](docs/interactive-rebase.md). Reorder, reword, combine or drop commits in a private preview. [Save a checkpoint](docs/rebase-sessions.md) before leaving.

![Flux history](docs/screenshots/history-dark.png)

Press **F3** in a repository to explore [commit history](docs/history.md), search with **/** and open a read-only diff with **Enter**. Inspect merge parents, browse historical files and manage [local tags](docs/tags.md). Local writes require Git 2.39+ and a supported SHA-1 repository.

Use **Shift+F3** to inspect [stashes](docs/stashes.md), local reflogs and [recovery points](docs/recovery.md). Select a commit and press **Space** for reviewed [cherry-pick, revert and reset](docs/advanced-operations.md). These are conservative local operations. Read the restrictions before using them on important work.

[Light theme](docs/screenshots/history-light.png) · [Commit graph](docs/commit-graph.md) · [Branch management](docs/branches.md) · [History measurements](docs/benchmarks.md#phase-9)

[Working changes](docs/working-changes.md) · [Diff engine](docs/diff-engine.md) · [Repository management and shortcuts](docs/repository-management.md) · [Dark appearance](docs/screenshots/workspace-tabs.png) · [Design system](docs/design-system.md)

## Run from source

Install [rustup](https://rustup.rs/) and the [native build prerequisites](docs/development.md). From the repository root, run

```sh
cargo build --workspace --locked
cargo run -p flux
```

Choose Open repository or pass a path with `cargo run -p flux -- "/path/to/repository"`. Nested paths work. Pass multiple paths to open multiple tabs. Closing a tab keeps its library entry. Removing the entry leaves files on disk. See [engine limitations](docs/git-engine.md) for ownership, filters and status differences.

Use Cmd on macOS or Ctrl on Windows and Linux with O to open, N to create, Shift+C to clone, P to switch, R to refresh or Shift+W to close. Right-click a sidebar entry to organize it. Use the command palette (Cmd/Ctrl+Shift+P) to toggle session restoration.

Review staged, unstaged or combined changes in inline and split views. Search unfolded lines with Cmd/Ctrl+F, navigate hunks with F7 and files with F8. Diff options include context, wrap, whitespace, syntax, source copying and opening a working file externally. Use F6 to stage, Shift+F6 to unstage, F5 for a hunk, Shift+F5 for marked lines and F9 to compose a commit. Review the proposed operation before confirming. Press **Shift+F4** for [conflict resolution](docs/conflict-resolution.md), the [native editor](docs/merge-editor.md) and [supported continuation and abort](docs/interrupted-operations.md).

[Staging and restoration](docs/staging.md) · [Commits and identity](docs/commits.md) · [Write safety and recovery limits](docs/repository-mutations.md)

Install a maintained Git 2.39+ on PATH for local writes and the test suite. Cloning requires at least 2.30. Inspection and local creation work without the Git executable. Never embed credentials in a clone URL.

Developers can run the isolated component gallery with `cargo run -p flux --features gallery` using the same workspace.

Flux uses Rust 2024 and GPUI 0.3.0. The [Git engine](docs/git-engine.md) uses Gitoxide 0.91.0. See the [benchmarks](docs/benchmarks.md). See the [architecture](docs/architecture.md), [roadmap](docs/roadmap.md) and [contribution guide](CONTRIBUTING.md).

[MIT license](LICENSE)

## GitHub collaboration preview

Use Cmd/Ctrl+Shift+P → Accounts and open a GitHub repository overview for [issues](docs/issues.md), [discussions](docs/discussions.md) and local activity. Save drafts explicitly. Opening a detail caches private plaintext on this device. See [retention and recovery](docs/collaboration.md). [Notifications](docs/notifications.md) open in the browser. These workflows have fixture coverage. Production authorization remains unverified. Local Git requires no account.

## Hosted stacks

Use **F1 → H** in a local stack to inspect [stacked pull requests](docs/stacked-pull-requests.md). The supported GitHub.com subset uses same-repository heads and one [reviewed step](docs/stack-synchronization.md) at a time. Live authorization remains unverified.
