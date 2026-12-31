# Local development

Install [rustup](https://rustup.rs/). At the workspace root rustup selects Rust 1.101.0 with rustfmt and Clippy. Rust 1.97.1 failed to compile GPUI's macro crate during initial setup. Keep the toolchain pin and Cargo.lock under review together.

## Native prerequisites

- macOS — install Command Line Tools with `xcode-select --install`. Use a Metal-capable Mac. GPUI compiles shaders at runtime and uses font-kit. Apple Silicon with Command Line Tools was exercised here.
- Windows — start with the MSVC Rust target, Visual Studio Build Tools with Desktop development with C++, a Windows SDK and DirectX 11 support.
- Linux — provide a C/C++ toolchain, pkg-config, fontconfig, FreeType, xkbcommon, X11/XCB and Wayland development libraries, graphics drivers and a graphical session. Both display backends are enabled.

Windows and Linux prerequisites are starting points. Neither platform has been compiled or run here. Check [GPUI setup](https://gpui.rs/docs/) when installing on a new platform.

The auth build also needs CMake and a C compiler for aws-lc-sys. On Debian or Ubuntu install libdbus-1-dev and pkg-config. A running session bus with an unlocked Secret Service collection is needed for Linux sign-in.

## Build and debug

Run `cargo build --workspace --locked` then `cargo run -p flux`. Use `cargo run --release -p flux` for performance measurements. Development builds retain line tables. For a panic, set RUST_BACKTRACE=1. On macOS use `rust-lldb target/debug/flux` and enter `run` to launch under the debugger.

Tracing goes to stderr. Look for startup, window opening, toggle state and shutdown. On macOS GPUI may warn about duplicate San Francisco font faces. Text rendered correctly during initial testing. A warning about missing font-kit indicates a backend feature regression.

## Local state

The `layout-v2` file stores appearance, width and sidebar visibility as whitespace-separated fields such as `System 224 false`. With no v2 file Flux reads the legacy `sidebar-hidden` boolean and retains it when writing the new file on the next changed shutdown. Width is restricted to 176–360 logical pixels. The data directory is reserved for local application state. Defaults follow the directories crate.

| Platform | Configuration | Local data |
| --- | --- | --- |
| macOS | ~/Library/Application Support/org.fluxdesktop.Flux | Same directory |
| Linux | $XDG_CONFIG_HOME/flux or ~/.config/flux | $XDG_DATA_HOME/flux or ~/.local/share/flux |
| Windows | %APPDATA%\fluxdesktop\Flux\config | %LOCALAPPDATA%\fluxdesktop\Flux\data |

Use Appearance → Reset theme and layout to return to System and the visible 224-pixel sidebar. For malformed settings quit and move the affected file aside. On a read error Flux logs a warning and leaves the original file alone.

## Validation

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

Use `cargo test -p flux-core` for the isolated storage tests. Each creates its own temporary directory.

For a graphical smoke test, start Flux, check the title and empty state, then resize down to the minimum and back. Toggle the sidebar by clicking, with Cmd+B or Ctrl+B and through View where available. Close the last window and verify process exit. Relaunch to check persistence. Restore the initial state and quit with Cmd+Q or Ctrl+Q. Confirm clean shutdown in stderr. Record OS, architecture and any rendering or input differences.

## Gallery and UI regression checks

```sh
cargo run -p flux --features gallery
cargo check --workspace --features gallery
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --features gallery
cargo build -p flux --features gallery
```

The gallery ignores saved preferences and writes none. Run without the feature to return to Flux. The test target enables GPUI test support for simulated input and a controlled clock. Run `cargo test -p flux --features gallery` for the shell and gallery suites.

Compare the [reference images](screenshots/) with a 1000 × 660 content area at 2× scale. The production shots use a 279-pixel sidebar, the gallery uses the default 224. Inspect the selected option, focus ring, shortcuts, cropped text and divider alignment. Repeat at 600 × 360 and check that the palette remains usable. Test system changes separately from manual overrides. A screenshot is a reference, not an automated pixel comparison.

## Repository validation

Use a recent Git on PATH for the tests and benchmarks (tested with Apple Git 2.39.5, including SHA-256, init -b and local submodules). The desktop inspector itself runs without Git. Fixture helpers clear inherited configuration and use temporary directories. Run the following from the workspace root.

```sh
cargo test -p flux-git
cargo test -p flux picker_refresh
cargo bench -p flux-git --bench inspection
cargo build --workspace --locked
cargo run -p flux -- "/path/to/temporary/fixture"
```

Use a disposable repository outside the checkout. Open a nested folder, edit a file externally, stage it with Git, then edit it again. Check both status columns, manual refresh and the idle state. Switch during a refresh, cancel an open, close the repository and quit while a scan runs. Repeat with linked, detached and unborn fixtures. Try a non-repository folder. Compare [clean](screenshots/repository-clean.png), [changes](screenshots/repository-changes.png) and [error](screenshots/repository-error.png) at the default sidebar width. See [benchmarks](benchmarks.md) for methodology.

## Library and provisioning checks

Use a maintained Git 2.30+ and a disposable app profile. Keep all fixture directories outside existing worktrees. A normal launch remembers paths in the local data directory. On macOS use a separate HOME for the already built binary. On Linux isolate XDG_DATA_HOME and XDG_CONFIG_HOME as well.

```sh
cargo test -p flux-core registry
cargo test -p flux-git --test provision
cargo test -p flux dialogs_switcher
cargo bench -p flux-core --bench registry
cargo bench -p flux-git --bench inspection
cargo test --workspace --all-features
cargo build --workspace --all-features --locked
```

Launch the default build with multiple temporary paths. Switch tabs, change an inactive fixture externally, reactivate and verify current status. Check search, aliases, favorites, groups and order after relaunch. Move a fixture externally, locate it, remove it from Flux and check that its files survive. Test existing-file collisions and cancellation. A failed clone can leave partial output. Inspect only your own disposable fixtures. The normal suite uses local Git transports and requires no remote account. Public HTTPS or SSH smoke tests must remain separate.

Phase 4 graphical validation used macOS 15.5 Apple Silicon with isolated storage. A temporary native GPUI driver exercised the actual dialogs, creation, local and public HTTPS cloning, cancellation, failure, grouping, switching, relocation and removal. The test harness covers picker responses, typed input and keyboard actions. The driver was removed. Windows, Linux, authenticated SSH and OS drag-and-drop still require native checks.

## Working changes validation

Run `cargo test -p flux-git --test diff` for engine boundaries and `cargo test -p flux review::` for the GPUI interaction fixtures. Run both default and gallery checks. Grammar crates compile bundled native parsers with the platform C toolchain. No external parser, editor service or network is needed for the fixtures. See [benchmarks](benchmarks.md) for the larger workload.

For visual QA, create a temporary repository outside the checkout. Commit a small source file, change and stage one line, then change another on disk. Inspect all three comparisons. Verify selection, copying, search, focus restoration, expansion, both themes, narrow fallback, wrapping, resizing and external refresh. Include a real image pair, malformed data, an oversized file, a second tab and shutdown during loading. Compare against [reference captures](working-changes.md#native-captures). Keep fixtures, profile and any control driver isolated from normal user data. Never commit QA instrumentation.

## Validating local writes

Use Git 2.39+ and isolated repositories. The mutation backend reads effective configuration so use a clean test account or isolated home when testing policy. Run `cargo test -p flux-git --test mutations`, `cargo test -p flux-git`, `cargo test -p flux review::` and `cargo bench -p flux-git --bench mutations`. Run workspace checks, Clippy, tests and locked builds both with and without `--all-features`. Gallery substitutes virtual-list and confirmation tests for production review. Phase 5 had three production review tests. Phase 6 adds a fourth for staging, drafts, failure and retry.

In disposable fixtures, compare `git ls-files -s -z`, `git diff --cached`, working bytes and `git log -1 --format=fuller` after each action. Test a mixed file, marked batch, initial commit, failed commit retry, amend, undo, external modification after review and recovery refusal after another edit. Exercise linked worktrees and a competing lock. Never remove locks outside test fixtures. See [native captures](staging.md).

## Phase 7A reliability checks

The desktop requires exclusive access to the local data profile. Quit another Flux instance before testing that profile. Use separate temporary homes to test independent instances. A lock file remaining after exit is expected. Its open file handle carries the lock. The gallery bypasses production storage.

Run `cargo test -p flux-git process::tests` for child supervision and `cargo test -p flux-core` for profile locking, layouts, registry and draft persistence. Add the validation commands above, both desktop configurations and the [benchmark suite](benchmarks.md). Use Git 2.39 or newer. Keep Git config changes local to fixtures. The CI matrix in [validate.yml](../.github/workflows/validate.yml) uses command-line engine tests separately from desktop builds and GPUI tests. The Linux job lists the development packages. Use the pinned toolchain with rustfmt and Clippy. Windows requires MSVC build tools and Git for Windows. Verify native dialogs, clipboard, graphics, focus, editor, watch events, permissions and shutdown interactively on each OS before release.

For a restart check, edit subject and body in two repositories, wait beyond 300 ms, quit, reopen each composer and compare. Test Clear draft, failed and successful commits and Save drafts locally off. Attempt a second launch with the same test profile. It must exit before loading state. Check [restored draft](screenshots/draft-restored.png) and [timeout](screenshots/git-timeout.png) reference captures. Test deadlines with a disposable local test executable only in a private per-process PATH. Never replace system Git or modify a real repository for these checks.

## Phase 7B validation

Use `cargo test -p flux-auth` for deterministic offline mocks, `cargo test -p flux --test helper` on Unix for a real Git credential exchange with a synthetic response, and `cargo test -p flux cancellation_and_picker` for the GPUI harness. Run `cargo test -p flux-auth native_roundtrip -- --ignored` separately in an unlocked test session. This creates and removes a synthetic grant in a random test namespace. Never use an existing account as a smoke test. The ignored test requires a real OS service and is run manually.

See [registration](authentication.md) for debug and release configuration. Validate on a separate OS profile. Open Settings → GitHub accounts, request and cancel a code, reconnect, switch defaults, test a second account and set separate repository and remote preferences. Restart and check links. Only use an authorized disposable installation for real private clone and revocation. Check that local work and URL cloning survive missing or locked storage. Never capture real codes. The gallery build excludes the account interface.

The GitHub adapter uses ureq 3.6.1 with rustls 0.23.49 and WebPKI roots, keyring 3.6.3 with target backends, zeroize 1.9.2 and nix 0.31.3 for Unix peer credentials. These direct additions offer MIT terms. The TLS dependency tree includes AWS-LC and third-party notices. Preserve dependency notices when distributing. No new runtime, provider SDK, web view or password input was needed. The small synchronous endpoint set avoids additional reqwest, octocrab and OAuth client stacks.

## Phase 7C validation

Run `cargo test -p flux-git --test remote`, `cargo test -p flux remote_review_and_tab_isolation`, `cargo test -p flux-git process::tests` and `cargo bench -p flux-git --bench remote` alongside workspace checks. Use a clean test profile. Fixtures create temporary bare servers, local clones and synthetic history. No live network or account is needed for the automated suite.

For native QA, use an isolated profile, one fresh bare repository and two disposable clones. Publish a branch, advance the peer, fetch and pull cleanly. Diverge the two tips and check rejection. Change the server after reviewing an explicit lease and verify its newer ref survives. Inspect the active index and a separate unrelated branch after every operation. Verify light and dark screens, narrow layouts, keyboard focus, tab switching, cancellation and shutdown. Only test hosted writes against an explicitly authorized disposable installation.

## Branch verification

Run `cargo test -p flux-git --test branches`, `cargo test -p flux branch`, `cargo test -p flux-core restart_and_rename` and `cargo bench -p flux-git --bench branches`. The engine suite uses disposable refs. The app tests exercise picker keys, comparison action restrictions and interrupted push verification across independent requests.

For native QA use an isolated profile and temporary repositories. Create linear, diverged and conflicting tips plus a linked checkout. Exercise F2 and Shift+F2, resize in both themes, check favorite restoration and confirm that shortcuts cannot stage from a comparison. Compare the preview against Git merge-tree, then inspect status, tree and ordered parents. Verify stale source and dirty checkout rejection. Use a disposable bare remote for interruption tests. Never push the project or use real account data for QA.

## [Commit history](history.md)

Run `cargo test -p flux-git --test history`, `cargo test -p flux-git octopus` and `cargo test -p flux history_selection`. Use the default desktop for UI tests. The all-features gallery omits production history. Run `cargo bench -p flux-git --bench history` for generated repositories. Set FLUX_MILLION=1 to add the million-change run. Use disposable profiles and fixtures for all writes. Check F3, /, arrows, Enter, parent changes, inspector dragging, paging, tab switches and quit during an open walk in both themes.

## [Advanced local operations](advanced-operations.md)

Run `cargo test -p flux-git --test advanced`, `cargo test -p flux movement_navigation` and `cargo bench -p flux-git --bench advanced`. In an isolated owned worktree, test Shift+F3, keyboard selection, layer comparisons, preview cancellation, confirmation and recovery after reopening. Check HEAD reflog bytes across a stash round trip. Never use the contributor checkout for a write test.

## Conflict workflows

Run cargo test -p flux-git --test conflict and cargo test -p flux edit_and_reopen. In an isolated profile compare git ls-files -u before Save and after Stage. Exercise stale writes, both themes, narrow layouts, relaunch and quit with a dirty draft. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Run cargo test -p flux-git --test rebase, cargo test -p flux-git --test conflict and cargo test -p flux planner_moves_and_resumes. In a disposable profile check F3, R, save, restart and preview. Compare mappings with git log and review the protected tip. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

Run `cargo test -p flux-git --test analysis`, `cargo test -p flux investigate_history` and `cargo bench -p flux-git --bench analysis`. In an isolated profile and disposable repository test **F3**, **I**, **W** and **F**. Check [bisect](bisect.md) through restart, marks and End. Compare branch, tip, status and disk bytes with the baseline. Never use a contributor checkout.

## GitHub platform

Run `cargo test -p flux-auth` and `cargo bench -p flux-auth --bench accounts`. On a disposable unlocked test profile, `cargo test -p flux-auth vault::native_roundtrip -- --ignored` exercises a unique OS vault entry. Follow [setup](github-app-setup.md) for authorized live testing. Never use a personal account or real grants for fixtures.

## Pull request integration

Run `cargo test -p flux-auth pulls::`, `cargo test -p flux review_focus_and_cancellation` and `cargo bench -p flux-auth --bench reviews`. Use synthetic data. Live writes require explicit authorization and disposable resources. See [review limits](code-review.md).

## Collaboration checks

Run `cargo test -p flux-auth -p flux collaboration` without gallery features. Open Accounts via Cmd/Ctrl+Shift+P. With panel focus use / to filter a list, R to refresh detail and Escape to return from an input. Use isolated profiles and synthetic data. Check [setup](github-app-setup.md) before separately authorized live tests. [Screenshots](screenshots/collab-accounts.png) show the normal disconnected panel. Other collab captures use a temporary native fixture harness.

## Delivery validation

Run `cargo test -p flux-auth -p flux delivery` and `cargo bench -p flux-auth --bench delivery`. Use Accounts → Browse for [setup](github-app-setup.md). Fixture captures use a temporary native harness and synthetic provider responses. No fixture launch switch ships. Always isolate profiles, downloads and draft data. Verify rerun and cancel requests only on explicitly authorized disposable resources.

### Phase 12D evidence

Default tests passed 207 and gallery/all-feature tests passed 193 on macOS arm64, each with the single intentional credential-store skip. Standalone Git passed 126 and authentication passed 43 with that skip. The isolated Keychain test passed separately. Formatting, both workspace checks, both strict Clippy runs, both locked builds, existing benchmark suites and the delivery benchmark completed.

Native dark and light fixtures exercised a [33,600-line job](screenshots/delivery-logs.png), [keyboard search returning 4,800 lines](screenshots/delivery-search.png), [local draft](screenshots/delivery-draft.png), [failure review](screenshots/delivery-control.png), [uncertain state](screenshots/delivery-pending.png) and [asset list](screenshots/delivery-assets.png). The native harness seeded views, not real GitHub sessions. Automated provider tests cover write revalidation, file collisions and stale attempts. No end-to-end dispatch, hosted credentials, network transfers, actual publication, PR-to-history round trip or Windows/Linux runtime validation was performed.

## Linked worktrees

Run `cargo test -p flux-git --test worktrees`, `cargo test -p flux worktree_switch`, `cargo test -p flux comparison_keeps` and `cargo bench -p flux-git --bench worktrees`. Use isolated profiles and sibling directories outside the project. Exercise F11, Shift F11, external mutation, stale review, locked and unavailable checkouts. Verify paths, branch tips, index and disk bytes with Git before and after. The gallery excludes production controls. See [worktree lifecycle and limits](worktrees.md).

### Phase 13A validation record

Apple Silicon macOS, Apple Git 2.39.5. Formatting, workspace checks, strict all-target Clippy, tests, locked builds and diff whitespace checks passed. Default tests passed 220 with one ignored. All features passed 203 with one ignored because the gallery replaces the production workspace. Standalone Git tests passed 133. Standalone authentication tests passed 43 with one ignored. The ignored native vault roundtrip passed separately.

Native debug validation used disposable repositories and profiles. It covered both themes, resizing, keyboard focus, creation, registration, switching, status scans, independent edits, branch navigation, committed comparison, a locked entry, blocked dirty removal, clean removal with branch retention, external relocation and repair, simulated pending intent on restart and normal shutdown. The issue and PR forms used synthetic inputs. Lock execution was exercised through the GPUI harness and Git tests. Ordinary relocation was tested in the engine. Zed and Terminal launches, live GitHub accounts, Windows and Linux were not verified. See [captures](parallel-development.md#native-examples).

## [Local stacks](stacked-branches.md)

Use cargo test -p flux-git --test stacks, cargo test -p flux stack_review and cargo bench -p flux-git --bench stacks. Use a disposable profile for graphical testing. Check exact heads, checkout bytes and recovery refs. Simulated journal interruption and real lock rejection do not establish crash durability.

## Hosted stacks

Run cargo run -p flux --locked for production behavior. For a disposable checkout with an explicit local stack use cargo run -p flux --features stack-fixtures -- /absolute/path in an isolated test profile. Open F1 then H. Outside the editor use digits 1 through 9 for aligned, partial, compose, wrong base, merged, adoption, uncertain, tracking difference and unlinked. Scenario 8 needs a differing origin tracking tip. The simulated panel disables writes. Other app features still act on real data. All features selects the gallery instead.
