# Phase 14 production readiness

## First increment

Stack health and hosted inspection share one snapshot-based relationship pass. The engine checks the object IDs as commits in one ordered Git response, then runs a left/right count per present edge. A zero exclusive count proves that side is the unique merge base in a complete graph. Divergence still needs all merge bases. A missing branch leaves its adjacent rows unavailable without shifting later rows. Shallow and grafted histories retain the existing unknown-ancestry guard.

For eight aligned edges the ancestry commands fall from 32 to 9, excluding repository setup, configuration, remote comparisons and checks for moved boundaries. The result belongs to one inspection. No global history cache or authorization survives a refresh. Publication still revalidates each endpoint. A PR whose observed head disagrees with the remote ref cannot be adopted from that observation.

## Repeatable checks

Follow [development](development.md) for the default and all-feature builds. The desktop CI matrix also runs the following commands because the gallery replaces the main workspace in the all-feature configuration.

```sh
cargo clippy -p flux --locked --features stack-fixtures --all-targets -- -D warnings
cargo test -p flux --locked --features stack-fixtures
cargo test -p flux-git --locked --test stacks --test branches
cargo test -p flux-auth --locked pulls::stacks
cargo bench -p flux-auth --locked --features stack-fixtures --bench hosted
cargo bench -p flux-git --locked --bench stacks --bench branches
```

The last four commands are focused local checks. Compare the same build profile, fixture and hardware without concurrent builds. Record wall time and variability separately from command counts. The hosted benchmark uses real local history and simulated responses for eight and sixteen members. It excludes authentication, provider latency and rendering.

## Open release gates

- Obtain successful desktop and engine matrix results on macOS, Linux and Windows. Exercise packaged native startup, input, display scaling, suspend and clean exit on each supported OS.
- Measure large repositories, sustained memory, UI frame times and background cancellation under load before setting regression budgets.
- Exercise process termination at intent, send and verification boundaries in disposable profiles. Verify that reopening preserves evidence and cannot automatically resubmit.
- Validate an unlocked test vault and authorized disposable GitHub App installation, including revocation, rate limiting, protected branches and interrupted publication. Record live evidence separately from simulations. Never use personal remotes for mutation tests.
