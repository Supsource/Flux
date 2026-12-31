# Architecture

## Current boundaries

Cargo resolves one lockfile for five members. The flux binary depends on flux-core, flux-ui, flux-git and flux-auth. The auth crate depends on flux-git for cancellation and a destination-bound transport credential. The Git engine has no dependency on account storage or the hosting API. Only flux and flux-ui link GPUI.

- flux-auth separates provider requests (api.rs), native secret storage (vault.rs), account persistence and selection (lib.rs). The desktop accounts.rs overlay drives worker jobs, displays only the public verification code and rejects stale results. No account database or secure store opens during launch. The [authentication guide](authentication.md) covers registration.
- `crates/flux/src/main.rs` composes the application, registers actions and the native menu, opens one window and exits on last close. A GPUI global owns the session because preferences must survive destruction of the root view.
- `crates/flux/src/shell.rs` renders the workspace and manages overlay focus. Commands in `commands.rs` separate preference updates from window actions. The `gallery` feature substitutes an in-memory showcase for production content and skips preference loading.
- `crates/flux-core/src/registry.rs` stores local library metadata and tab order separately from preferences. The versioned file keeps native paths. No database or runtime dependency is required.
- `crates/flux/src/library.rs` coordinates registry saves, restoration, selection and background writes. Its views module composes the navigator, tabs, progress and dialogs. See [repository management](repository-management.md).
- `crates/flux/src/repository.rs` owns active and suspended repository state, cancellation, refresh coalescing, picker results and delivery to the active changes view. Snapshot generation checks happen before delivery.
- `crates/flux/src/review.rs` owns per-tab UI state, asynchronous navigation and a single active document. The review directory separates actions, background layout, GPUI code painting and file navigation. Its workers use the [diff engine](diff-engine.md). Presentation preferences live in the versioned registry, with defaults for older files. Review preferences exclude source and image data. Explicit restoration saves a private recovery file.
- `review/write.rs` coordinates the proposal, confirmation and worker receipt. `review/composer.rs` owns tab-local input entities. [Mutation plans](repository-mutations.md) and repository preconditions live in flux-git. flux-core supplies the recovery directory.
- `crates/flux-git` owns repository identity, backend selection, typed metadata, status, process probes, explicit creation and cloning, and watcher signals. Its synchronous [engine API](git-engine.md) runs on workers. It has no UI or runtime dependency.
- `crates/flux-ui` provides design tokens, original vector icons, controls and short-text editing. It has two consumers within the desktop application, the shell and development gallery. See [design system](design-system.md).
- `crates/flux-core/src/lib.rs` defines typed preferences and a small concrete storage adapter. Keeping them together avoids a separate infrastructure crate for three fields. Only the adapter knows the disk format.

## Work and failure handling

The shell can paint before preferences load. The library loads a separate bounded drafts file alongside the registry. A cancellable timer coalesces edits, and worker-side revision checks serialize publication. [Process supervision](process-supervision.md) stays inside flux-git. GPUI's background executor does directory discovery and disk access. A foreground task applies the owned result unless the session has already changed. An edit during initial loading takes precedence over the entire stored snapshot. App-scoped startup tasks are detached. There is no second event loop. Keep future view tasks scoped to their owners, with cancellation and generation checks for results from superseded requests.

Missing settings select defaults. Read failures emit warnings and disable saving for this session so corrupt data survives. On normal quit a worker replaces the setting using a temporary file in the same directory. GPUI 0.3 limits shutdown callbacks to 200 ms. Early exit before loading, slow disks and crashes can lose this preference. Before starting the GPUI event loop, production holds an exclusive profile.lock file handle through shutdown. A second launch exits with a diagnostic. No automatic forwarding occurs. This is unsuitable for repository transactions.

Use standard I/O errors at storage boundaries and structured tracing at the point of recovery. Window creation failures log and request quit. Add domain errors when callers need distinct recovery actions.

## Appearance and interaction

The session holds the requested appearance. GPUI reports platform appearance changes and receives native overrides. A separate Theme global holds resolved colors. Changing the palette refreshes existing views and preserves field entities, scroll state and focus. The sidebar clamps its displayed width to reserve 300 logical pixels for content. Resizing the whole window does not overwrite the preferred width.

GPUI handles pointer dispatch and button activation. The shell owns a single active overlay and its return focus target. Register new commands in commands.rs with an icon, label, optional shortcut hint and execution path. Bind actual shortcuts in main.rs and handle them in the shell. Keep expensive command execution off the foreground thread.

## Growth plan

Introduce modules when features arrive. Split into crates when sharing, build cost or dependency isolation warrants it.

- Keep repository identity and inspection in flux-git. Move orchestration to core as additional clients need it. Test compatibility with real fixtures before changing backends.
- Reuse the diff engine for new endpoints. Build merge and history/graph computations over explicit inputs. Bound CPU work and caches. Serialize mutations against shared repository resources and define durable recovery before performing writes.
- Keep authentication and hosting optional. Use OS credential stores. Future CLI and agent entry points should reuse application operations without a window. Share visual components within the GPUI layer.

## Reference decisions

[Zed](https://github.com/zed-industries/zed/blob/main/crates/zed/src/main.rs) illustrates composing services at startup. [GPUI](https://github.com/zed-industries/gpui) is evolving independently. Pin the Apache-2.0 platform and UI packages together and check published examples when upgrading. Runtime Metal compilation removes the offline shader compiler dependency at a potential startup cost. Test Linux input fairness and EGL error handling before release given upstream's [optional patches](https://docs.rs/crate/gpui/0.3.0/source/README.md).

[GitUI](https://github.com/gitui-org/gitui/tree/HEAD/asyncgit) separates asynchronous Git work from input. [GitHub Desktop](https://github.com/desktop/desktop/blob/HEAD/app/src/lib/git/core.ts) centralizes process errors. [rgitui](https://github.com/noahbclarkson/rgitui/blob/HEAD/Cargo.toml) demonstrates how GPUI, Git and graph modules can grow independently. The component library is independent of repository concepts beyond semantic color names and icons.

Flux source is MIT. Dependency licenses remain separate. Include applicable licenses and notices with distributions and audit the resolved target-specific tree before packaging.

## Remote synchronization

The desktop sync.rs module schedules background inspections and reviewed requests. sync/views.rs composes the repository toolbar and modal. Requests retain their selected account and reviewed state. Registry IDs route progress. The common Git directory identifies the writer domain. The engine exposes [flux_git::remote](remote-operations.md) from mutation/remote, with separate config, transport and pull modules. No new crate, runtime or provider SDK was added. Gitoxide handles repository discovery and snapshots. Standard Git handles config compatibility, ancestry traversal, transfers and checkout.

## Branch management

The desktop branches module coordinates a virtual picker, management panel, comparisons and review dialogs. flux-core owns local organization and verification files. The framework-independent flux-git mutation/branches module owns [identity and edits](branches.md), [comparison](branch-comparison.md) and [merge planning](merging.md). It shares the existing supervisor, common-directory lease and checkout policy. The review module renders immutable commit files with writes disabled. The remote desktop request now takes a profile publication lock and records [pending verification](remote-operations.md#persistent-verification) before sending.

## [Commit history](history.md)

The desktop owns the active query, generation, selection, inspector and worktree-specific return state. The worker owns the supervised cursor while paging. The engine computes graph topology without GPUI. Only visible rows create native graph elements. Selection uses a separate cancellation token so changing rows does not kill pagination. FileComparison carries immutable endpoints independently of a branch relationship.

## [Advanced local operations](advanced-operations.md)

The operations panel in `flux/src/history/operations.rs` shares History’s session, cancellation generation, virtual list and comparisons. The worker API lives under `flux-git/src/mutation/branches/advanced`. Plans contain owned data. The GPUI writer gate and engine lease have different lifetimes. Recovery refs remain in the repository.

## Conflict workflows

History owns editor sessions, cancellable reads and generation checks. The branch writer gate serializes desktop requests. Git state and publication stay in flux_git::conflict. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

The History operations desk hosts the planner. flux_git::advanced owns typed replay, checkpoints and publication. The conflict module owns standalone draft persistence and shared text merging. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

The history Catalog owns [analysis](historical-analysis.md) and [bisect](bisect.md). The desktop investigation view schedules cancellable reads and routes decisions through the branch writer gate. It drops late results by worktree and generation.

## GitHub platform

The five-crate boundary remains unchanged. [GitHub repository operations](github-integration.md) share flux-auth identity validation, typed HTTP requests and vault access. Only numeric hosting links enter flux-core. Provider metadata never authorizes a Git mutation.

## Pull request integration

The [review subsystem](pull-requests.md) lives in flux-auth/src/pulls. GPUI state remains in flux/src/accounts/pulls.rs. Provider patches retain independent coordinates and reuse native diff styling without exposing staging controls.

## Collaboration boundary

The desktop delegates Tasks to flux-auth on a background worker. The shared GitHub session handles both REST and fixed GraphQL requests. flux-core stores local issue references. Local branch execution remains in flux-git. See [data flow](collaboration.md).

## Hosted delivery

[Actions](github-actions.md), [releases](releases.md) and [settings](repository-settings.md) use flux-auth/src/delivery. Typed tasks, rows and opaque write reviews keep network, persistence and transfer work outside GPUI. The desktop Accounts panel owns navigation and ephemeral input. No new crate or executor.

## Linked worktrees

The common directory identifies the repository family. The individual administrative directory identifies the checkout. The library stores the verified root and family hint separately. Older registry files default to unknown families and both new preferences off. Opening or registering supplies the hint incrementally, with no startup scan. Never use the hint to authorize Git commands.

The foreground owns the selection and job generation. One cancellable job at a time can publish to a manager. A write holds the panel open. Reads are discarded when superseded. Active monitoring and the bounded parked queue remain in repository.rs. Only verified immutable commit bytes can cross checkout boundaries in the history preview cache. The existing common-directory lease serializes cooperating Git writers, including changes to checkout-local state. Git still owns its own locks. Administrative requests use a separate exclusive profile record, independent of remote verification and historical recovery. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

The desktop stack controller owns only view state and worker generations. flux_git::advanced::stacks owns profile books and Git decisions together because recovery crosses those boundaries. The UI passes a profile directory and an owned snapshot. No new crate, global cache or runtime.

## Hosted stacks

The desktop owns panel state. flux-auth combines provider observations with flux-git stack and transport state and uses flux-core for family locking. The Git engine has no dependency on GitHub. See [worker APIs](stacked-pull-requests.md).
