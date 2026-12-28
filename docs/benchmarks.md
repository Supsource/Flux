# Repository inspection benchmarks

Run `cargo bench -p flux-git --bench inspection` from the workspace root with a recent Git on PATH. The optimized standalone harness uses the integration fixture environment, fixed commit dates and temporary local repositories. It times each operation eight times using Instant. Each cell is **first call / median of the next seven**, in milliseconds. The first call includes any lazy initialization at that point. Fixture creation and prior operations warm filesystem caches. No cold disk-cache claim is made.

Apple M2, 16 GB, macOS 15.5 arm64, Rust 1.101.0 bench profile, Apple Git 2.39.5. Each fixture has N small tracked Rust files grouped by hundreds, a tracked .gitignore and N ignored build files. Dirty changes one tracked file. Enumeration adds another N untracked files.

| Operation | N = 250 | N = 5,000 |
| --- | ---: | ---: |
| Nested discovery | 0.072 / 0.029 | 0.054 / 0.017 |
| Open from root | 0.937 / 0.169 | 0.372 / 0.182 |
| Native clean | 2.876 / 2.063 | 8.532 / 7.023 |
| Git clean | 11.730 / 10.920 | 21.908 / 17.657 |
| Native dirty | 2.247 / 2.064 | 8.288 / 7.525 |
| Git dirty | 11.368 / 10.939 | 17.450 / 16.680 |
| File refresh with HEAD check | 2.189 / 2.145 | 5.710 / 5.461 |
| Native enumeration | 2.325 / 2.077 | 10.417 / 9.337 |
| Git enumeration | 12.280 / 11.196 | 21.296 / 19.912 |

Native status reuses an open handle and builds typed rows. CLI timing includes process startup and collecting raw `git status --porcelain=v1 -z -uall --renames` output with optional locks disabled. Both enumerate files. CLI output is not parsed inside the timer. These are end-to-end adapter costs on small synthetic files. They exclude watcher startup, window rendering, large binaries and real-world repository diversity. Repeat on an idle machine before drawing performance conclusions.
