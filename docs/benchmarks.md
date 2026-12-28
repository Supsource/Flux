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

## Phase 5 measurements

Same Apple M2 and toolchain. Run `cargo bench -p flux-git --bench diff`. The harness prints the first call and warm median of seven more calls, including result destruction. Generated lines contain numbered Rust assignments. Every tenth line changes a digit. The replacement case changes all function names together, exceeding the intraline hunk budget. The source case uses Flux's own MIT-licensed text.rs. Reprojecting cached rows uses the same Text with three lines of context.

| Optimized operation | First ms | Warm median ms |
| --- | ---: | ---: |
| 50 lines, owned bytes through text diff | 0.180 | 0.023 |
| 2,500 lines | 1.942 | 2.735 |
| 50,000 lines | 263.198 | 261.785 |
| 2,500-line replacement | 0.395 | 0.355 |
| Flux source including intraline | 0.168 | 0.139 |
| Rust syntax, one 2,500-line side | 34.914 | 12.023 |
| Worktree byte read, 2,500 lines | 0.030 | 0.011 |
| HEAD and disk retrieval plus comparison | 2.006 | 1.857 |
| Git process plus histogram patch output | 10.909 | 10.674 |
| Cached 2,500 inline / split projection | 0.017 / 0.005 | 0.004 / 0.004 |
| Cached 50,000 inline / split projection | 0.188 / 0.136 | 0.146 / 0.129 |
| Two 1,024 × 768 zero-filled PNG decodes | 0.989 | 0.880 |

The Git reference runs `git diff HEAD --histogram --no-ext-diff --no-textconv -- file.rs` over the same 2,500-line fixture. It includes process startup and collecting formatted stdout. The native measurement reuses a repository handle and returns structured data. Neither measures a desktop frame. These timings cannot establish an application speedup. Large scattered changes are substantially more expensive than one replacement run. Keep this work cancellable and off the UI thread.

### GPUI and native observations

Run `FLUX_PROFILE=1 cargo test -p flux review_scale -- --nocapture` in a POSIX shell. This increases the standard isolated interaction fixture to 5,000 small changed paths and one 30,000-line modified file. On a debug test build, opening through initial inline presentation took 1.291 s, cached split switching 33.5 ms and tree switching 12.8 ms. Twenty deterministic scroll jumps took 114.3 ms inline and 144.1 ms split. These single samples include GPUI test scheduling, layout and redraw. They exclude native GPU presentation and provide no frame-rate guarantee.

The macOS debug app with two fixture tabs sampled 101,104 KiB RSS on the large-file fallback and 111,824 KiB after visiting a 30,000-line document, jumping to row 5,000, requesting 45 rapid file switches and returning to Rust source. Sample with `ps -p PID -o rss=`. These different states include application, renderer and shared allocations. The samples do not measure peak memory or demonstrate a leak trend. Image upload, native frame times and full tab-switch latency need separate instrumentation.

### Earlier suites rerun

Registry load / search means in ms for 100, 1,000 and 10,000 entries were 0.654 / 0.096, 2.347 / 0.370 and 28.163 / 4.239. The largest load was about 11% slower than the Phase 4 sample. Five repository activations took 14.153 ms first and 10.455 ms warm, up from 9.989 ms warm. This exercises the worker lifecycle without the viewer.

| Inspection warm median, ms | 250 | 5,000 |
| --- | ---: | ---: |
| Native clean | 2.049 | 4.529 |
| Native dirty | 2.053 | 4.528 |
| Refresh | 2.085 | 4.598 |
| Native enumeration | 2.241 | 8.706 |

Small enumeration increased from 2.027 ms to 2.241 ms. Some other medians decreased. These single reruns during development cannot distinguish contention from a persistent regression. Repeat on an idle machine before attributing changes.

## Phase 6 local writes

Run `cargo bench -p flux-git --bench mutations`. Apple M2, macOS 15.5, Apple Git 2.39.5, Rust 1.101.0. Single optimized wall-clock samples in ms, one changed middle line per three-line file in one directory. Each Flux index timing includes preparation and publication from an existing snapshot. Refresh separately opens and snapshots. Git add and restore run afterward with warm caches and different validation work. No UI latency is included.

| Paths | Stage | Refresh | Unstage | Git add -A | Git restore --staged |
|---:|---:|---:|---:|---:|---:|
|1|90.395|1.199|42.862|8.564|8.647|
|100|89.206|2.397|41.599|11.458|8.563|
|1,000|152.554|15.050|45.143|42.424|9.993|
|5,000|441.113|79.948|68.305|184.773|15.538|

One selected addition took 55.287 ms, both halves of the replacement 55.576 ms, commit 79.336 ms and amend 78.287 ms. Commit timings start after identity inspection. Initial 5,000-path unstaging took 756.839 ms. Sharing tree scans across sibling paths reduced it to 68.602 ms in the next run. Concurrent build activity produced a 166.479 ms sample. Git subprocess startup, repeated checks and full-index comparisons remain substantial costs.

The registry suite's median of five 10,000-entry loads was 24.720 ms. Five activations took 10.146 ms warm. Native clean / dirty warm medians were 2.013 / 2.173 ms at 250 and 4.500 / 4.497 ms at 5,000. Refresh rose from 2.085 to 2.460 ms and 4.598 to 5.016 ms respectively. The reader now hashes the index around inspection. The 2,500-line diff rose from 2.735 to 3.175 ms, while 50,000 lines went from 261.785 to 259.966 ms. Retrieval and comparison took 1.917 ms versus 1.857 previously. These runs do not isolate causes.
