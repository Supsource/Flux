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

## Phase 4 measurements

Same M2, macOS and toolchain as above. Run `cargo bench -p flux-core --bench registry`. Each synthetic file contains native temporary paths and ten open tabs. Values are arithmetic means of 20 optimized iterations. Load includes file reading, JSON decoding, registry validation and reconstruction of tab IDs. Search includes fuzzy matching for prj9 and ranking. Neither includes GPUI painting or disk inspection of each repository.

| Entries | Load (ms) | Search (ms) |
| ---: | ---: | ---: |
| 100 | 0.643 | 0.073 |
| 1,000 | 2.469 | 0.387 |
| 10,000 | 25.384 | 4.103 |

The inspection harness also cycles through five real temporary Git repositories with 100 tracked files each, opening, watching, snapshotting and dropping the monitor sequentially. The batch took 26.990 ms first and 9.989 ms warm median. This measures the worker portion of switching. The full native window was tested separately.

| Inspection rerun | 250 first / warm (ms) | 5,000 first / warm (ms) |
| --- | ---: | ---: |
| Discovery | 0.054 / 0.025 | 0.061 / 0.016 |
| Open | 0.277 / 0.166 | 0.345 / 0.178 |
| Native clean | 2.298 / 2.054 | 7.144 / 6.214 |
| Git clean | 11.758 / 10.822 | 18.067 / 15.559 |
| Native dirty | 2.243 / 1.997 | 5.974 / 4.681 |
| Git dirty | 11.088 / 10.773 | 15.554 / 15.187 |
| File refresh | 2.090 / 2.100 | 5.372 / 4.912 |
| Native enumeration | 2.581 / 2.027 | 9.923 / 8.576 |
| Git enumeration | 11.867 / 10.903 | 21.218 / 17.440 |

No warm native inspection median increased in this run. The 5,000-file native status medians were lower than the previous run. Run-to-run variation precludes attributing these changes to the implementation.

A debug native macOS smoke test used a fresh isolated profile and sampled `ps -p PID -o rss=` about two seconds after each launch. One small repository used 85,920 KiB. Reopening with four additional fixture arguments used 87,952 KiB. Relaunching without arguments restored five tabs at 87,312 KiB. The last active tab showed its three untracked files. These are single whole-process RSS samples, including the UI and shared pages. They do not isolate memory per repository or measure peak usage.
