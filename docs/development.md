# Local development

Install [rustup](https://rustup.rs/). At the workspace root rustup selects Rust 1.101.0 with rustfmt and Clippy. Rust 1.97.1 failed to compile GPUI's macro crate during initial setup. Keep the toolchain pin and Cargo.lock under review together.

## Native prerequisites

- macOS — install Command Line Tools with `xcode-select --install`. Use a Metal-capable Mac. GPUI compiles shaders at runtime and uses font-kit. Apple Silicon with Command Line Tools was exercised here.
- Windows — start with the MSVC Rust target, Visual Studio Build Tools with Desktop development with C++, a Windows SDK and DirectX 11 support.
- Linux — provide a C/C++ toolchain, pkg-config, fontconfig, FreeType, xkbcommon, X11/XCB and Wayland development libraries, graphics drivers and a graphical session. Both display backends are enabled.

Windows and Linux prerequisites are starting points. Neither platform has been compiled or run here. Check [GPUI setup](https://gpui.rs/docs/) when installing on a new platform.

## Build and debug

Run `cargo build --workspace --locked` then `cargo run -p flux`. Use `cargo run --release -p flux` for performance measurements. Development builds retain line tables. For a panic, set RUST_BACKTRACE=1. On macOS use `rust-lldb target/debug/flux` and enter `run` to launch under the debugger.

Tracing goes to stderr. Look for startup, window opening, toggle state and shutdown. On macOS GPUI may warn about duplicate San Francisco font faces. Text rendered correctly during initial testing. A warning about missing font-kit indicates a backend feature regression.

## Local state

The config file is named `sidebar-hidden` and contains true or false. The data directory is reserved for local application state. Defaults follow the directories crate.

| Platform | Configuration | Local data |
| --- | --- | --- |
| macOS | ~/Library/Application Support/org.fluxdesktop.Flux | Same directory |
| Linux | $XDG_CONFIG_HOME/flux or ~/.config/flux | $XDG_DATA_HOME/flux or ~/.local/share/flux |
| Windows | %APPDATA%\fluxdesktop\Flux\config | %LOCALAPPDATA%\fluxdesktop\Flux\data |

To reset this preference, quit Flux and move the file aside. On a read error Flux logs a warning and leaves the original file alone.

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
