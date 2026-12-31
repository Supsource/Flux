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

## Phase 7A reliability measurements

Same M2 host, macOS 15.5, Rust 1.101.0, Apple Git 2.39.5. For the index tests run `cargo bench -p flux-git --bench mutations` three times. Times below are wall-clock ms. Before is one pre-change run in this session. After is the median of three optimized runs using generated local fixtures. Results include processing, process startup and validation. They exclude UI activity.

| Paths | Stage before / after | Unstage before / after | Refresh before / after |
|---:|---:|---:|---:|
| 1 | 82.062 / 65.421 | 43.477 / 43.049 | 1.312 / 1.209 |
| 100 | 84.794 / 69.678 | 39.696 / 43.442 | 2.440 / 2.297 |
| 1,000 | 152.033 / 129.041 | 44.307 / 46.101 | 13.823 / 13.218 |
| 5,000 | 430.866 / 418.070 | 63.183 / 70.862 | 71.864 / 80.598 |

| Operation | Before | After |
|---|---:|---:|
| One selected line | 54.583 | 60.664 |
| Replacement hunk | 53.610 | 51.055 |
| Commit | 84.453 | 77.182 |
| Amend | 78.469 | 76.892 |

Five supervised version probes took 31.288 ms together. A repeat single-file stage including a fresh snapshot took 61.209 ms. Flux caches only the version by executable path, size and modification time, uses the Gitoxide object hash width, avoids untracked enumeration for tracked-only staging, shares attribute/config reads within each validation pass and avoids cloning the entire expected index map. Final checks, bounded drains and raw index format validation add cost. Several unstaging, refresh and line measurements increased. The timings do not isolate individual changes.

### Existing suites

Run `cargo bench -p flux-core --bench registry`, `cargo bench -p flux-git --bench inspection` and `cargo bench -p flux-git --bench diff`. At 10,000 registry entries load/search measured 27.653/4.261 ms. Five activations took 10.528 ms warm. The 5,000-file refresh warm median was 13.017 ms on one run. Two dedicated repeats measured 5.158 and 5.095 ms, close to Phase 6's 5.016 ms. The outlier was not reproduced. Warm 2,500 and 50,000 line comparisons took 1.624 and 274.491 ms. Rust highlighting took 12.058 ms. Host load and filesystem caching affect these measurements.

`FLUX_PROFILE=1 cargo test -p flux review_scale -- --nocapture` measured 1.323 s through initial inline layout, 32.879 ms to cached split, 119.837/137.584 ms for twenty inline/split jumps and 12.899 ms for tree redraw in the debug GPUI harness.

### Native macOS reproduction

1. Build `cargo build --workspace --locked`. Prepare an isolated home and a two-file repository with working changes. Prepare a second repository with 5,000 small files plus a 30,000-line Rust file. Change every small file and every tenth Rust line after committing. Use no personal repositories.
2. Run `HOME="$TEMP_PROFILE" /usr/bin/time -l target/debug/flux "$FIXTURE"` with a fresh profile, repeat with the same profile, then use the large fixture. Compare the starting Flux and window opened log timestamps. After about three seconds record `ps -p PID -o rss=,time=` and quit normally. Record the time utility's maximum resident set and process CPU time. The measured runs launched the debug executable in a temporary local macOS app wrapper.
3. For navigation, sample ps approximately every 80 ms while switching tabs, scrolling to row 5,000 in both presentations, resizing, rapidly advancing through 15 paths and staging the batch. Compare the resulting index count with standard Git. Close and reopen the large fixture several times. This session used a temporary GPUI action driver for interaction, removed after testing.

| Native run | Start log to window (ms) | RSS near 3 s (KiB) | Maximum RSS (bytes) | User / system CPU (s) |
|---|---:|---:|---:|---:|
| Small, fresh profile | 380 | 91,712 | 94,142,464 | 0.14 / 0.16 |
| Small, repeat | 169 | 86,640 | 94,027,776 | 0.16 / 0.04 |
| Large, existing profile | 135 | 103,856 | 106,577,920 | 1.34 / 0.18 |

The large standalone launch used staged changes. The interaction run began with 5,001 unstaged paths. Peak sampled RSS during interaction was 116,544 KiB. A later sample after repeated close/reopen and return to the small fixture was 109,024 KiB. This does not prove a leak or establish a memory ceiling. Window-open timing excludes work before tracing initialization and does not measure repository readiness or first GPU presentation. No cache purge, GPU frame capture or frame-rate measurement was performed.

## Phase 7B

Apple M2, macOS 15.5, Rust 1.101.0. Run `cargo bench -p flux-auth --bench accounts`. Release means on synthetic local data follow. No real store, API or clone timing is inferred.

| Work | Mean |
|---|---:|
| Read and validate 100 accounts, 1,000 iterations | 38.112 µs |
| Resolve one remote override, 100,000 iterations | 14 ns |
| Switch default and persist 100 accounts, 100 iterations | 3.827 ms |
| Parse 333 mock pages of 30, 50 iterations | 1.896 ms |
| Search 9,990 names, 100 iterations | 388.438 µs |

Repeat the Phase 7A commands above. Registry load/search at 10,000 took 26.330/3.708 ms. Five warm activations took 10.370 ms. Warm refresh at 5,000 paths took 5.119 ms. Warm 2,500/50,000-line comparisons took 3.160/262.199 ms. The shorter diff rose from 1.624 ms in 7A, near 3.175 ms in Phase 6. Rust highlighting took 11.698 ms. The debug review harness measured 32.257 ms cached split, 111.746/138.674 ms for twenty inline/split jumps and 12.564 ms tree redraw.

Three mutation runs gave line staging of 53.493, 53.881 and 55.662 ms and 5,000-path unstaging of 62.719, 86.710 and 65.733 ms. Medians improved versus 7A's 60.664 and 80.598 ms. The slow unstaging sample still exceeded that baseline. Large stage/refresh medians were 417.222/74.654 ms. Host contention and caches varied. Treat the spread as reason to repeat, without attributing causality.

For native startup, follow the macOS procedure above with two synthetic accounts in the active metadata file. One debug QA run measured 277 ms between start and window-open logs. Account metadata is loaded on demand. A repeat with the uninstrumented debug executable measured 202 ms with two saved accounts and two fixture repositories. These observations cannot establish a startup regression.

## Phase 7C

Run `cargo bench -p flux-git --bench remote`. The release fixture starts from a committed file, publishes to an isolated bare server, imports linear history using fast-import, fetches, integrates and pushes one further commit. Times are individual wall-clock observations in milliseconds on the same M2 host. Local transfers include Git startup, validation and ref publication. The synthetic linear commits reuse their tree, so checkout cost for a large changed tree remains unmeasured.

| Measurement | 20 commits | 10,000 commits |
|---|---:|---:|
| Initial config and snapshot | 21.97 | 14.24 |
| Publish and track | 146.11 | 142.78 |
| Fetch | 123.08 | 268.13 |
| Post-fetch snapshot | 1.26 | 1.26 |
| Tracking and divergence | 21.61 | 46.44 |
| Ten inspections reusing counts | 133.94 | 138.32 |
| Pull including another fetch | 255.15 | 334.45 |
| Post-pull inspection | 21.16 | 21.81 |
| Push | 96.59 | 172.05 |
| Post-push inspection | 22.25 | 23.23 |

Repeated inspectors still pay for local config processes. No history traversal runs from render. The benchmark excludes hosted latency, live authentication and server-side processing outside the bare fixture.

The existing 10,000-entry registry load/search measured 26.006/3.834 ms. Five activations took 10.136 ms warm. Warm 5,000-path refresh measured 5.087 ms. Warm 2,500/50,000-line comparisons took 1.614/265.949 ms. Debug review jumps took 109.307/136.896 ms for twenty inline/split moves. Account load, resolution, persisted switch, page parsing and search measured 60.156 µs, 17 ns, 4.098 ms, 2.212 ms and 367.304 µs.

Three runs measured line staging at 56.878, 56.853 and 51.388 ms and 5,000-path unstaging at 66.801, 67.805 and 61.971 ms. The medians rose from 53.881 and 65.733 ms in 7B to 56.853 and 66.801 ms. Large staging ranged from 419.271 to 682.763 ms. Account load also rose from 38.112 µs. Repeat under controlled host load before attributing regressions to specific changes. No safety checks were removed.

## Phase 8

On Apple M2, macOS 15.5 arm64, Rust 1.101.0 and Apple Git 2.39.5, run `cargo bench -p flux-git --bench branches`. The optimized fixture imports one changing file across a linear history with a named tip at each step and one initial commit. It then advances halfway through the middle fixture, adds independent local content and merges the remaining changes. Setup and fast-import are outside the timed intervals.

| Branches | Snapshot and tip metadata | 100 in-memory searches | Direct comparison |
|---:|---:|---:|---:|
| 100 | 59.36 ms | 1.18 ms | 117.03 ms |
| 1,000 | 101.15 ms | 6.53 ms | 99.20 ms |
| 10,000 | 871.37 ms | 55.66 ms | 165.22 ms |

At 1,000 branches, create took 158.28 ms, rename 136.27 ms, switch 227.98 ms, return 226.41 ms and safe delete 115.06 ms. Fast-forward preview and execution took 272.43 and 451.21 ms. Diverged comparison took 99.37 ms. Clean three-way preview and execution took 334.04 and 562.05 ms.

Catalog timing includes discovery, Gitoxide snapshot and metadata checks, Git startup, ref formatting, worktree enumeration and search preparation. Search times cover the engine query only. Comparison includes endpoint validation, counts, merge-base enumeration, file metadata and the first summary page. Edit and merge measurements start with a catalog in memory. They include subprocess startup, filesystem work and safety checks. Execution repeats the plan. These are wall-clock samples, without a GPU frame timer or a claim of isolated backend costs.

The 10,000-branch catalog varied from 0.87 to 1.77 seconds across development runs. Start with profiling redundant inspection and lazy tip enrichment. Do not put cold enumeration in the render path. A separate native fixture exposed 10,013 entries and narrowed to one on a four-digit query.

### Existing workloads

Same commands as Phase 7C. Warm 5,000-path refresh was 5.009 ms. Five activations took 11.045 ms. Registry load and search at 10,000 took 25.904 and 4.187 ms. Authentication metadata load averaged 49.505 μs, resolution 16 ns and persisted account switch 3.437 ms. The warm 2,500 and 50,000-line computations were 2.789 and 279.116 ms. Debug GPUI review_scale took 1.502 seconds through initial inline layout, 33.797 ms to switch to cached split and 128.562 and 154.478 ms for twenty inline and split jumps.

Median line staging across three runs rose from 56.853 to 65.602 ms. Median 5,000-path unstaging rose from 66.801 to 81.669 ms. Large staging ranged from 467.693 to 492.076 ms. Against the previous single sample, 10,000-commit local fetch rose from 268.13 to 298.95 ms, push from 172.05 to 201.81 ms and pull changed from 334.45 to 333.75 ms. At 20 commits fetch, push and pull took 119.50, 100.64 and 289.43 ms. These slower samples warrant controlled repeats. They do not establish causation. All transport writes targeted temporary local bare repositories.

## Phase 9

Measured locally on Apple Silicon macOS in optimized Cargo bench builds. These are individual wall-clock samples, without cache flushing or statistical confidence intervals. They include process and filesystem scheduling. Run the following from the workspace root.

```sh
cargo bench -p flux-git --bench branches
cargo bench -p flux-git --bench mutations
cargo bench -p flux-git --bench history
FLUX_MILLION=1 /usr/bin/time -l cargo bench -p flux-git --bench history
```

### Branch checkpoint

Newly generated 10,000-branch fixtures had distinct tips. Before the change, Git startup took 10.30 ms, a refs-only query 179.58 ms, a query with subjects and authors 201.99 ms, Gitoxide discovery 0.34 ms, snapshot 219.40 ms and the complete catalog including another snapshot 709.79 ms. These independent probes warm filesystem caches and cannot be added together. The 100 in-memory search passes took 56.44 ms. Bulk ref enumeration and repeated snapshot validation are substantial even before formatting. A process per branch would compound that cost.

Above 512 refs, branch records omit commit summaries, author and date. Git still checks object types. Tags retain separate peeling. The second run measured 180.30 ms for refs alone, 140.00 ms for snapshot and 629.86 ms for the complete catalog. 100 searches took 50.80 ms. Variation in snapshot time alone could account for most of the difference. No causal speedup is established. Cold ref access and revalidation remain targets. Smaller 1,000-branch catalogs varied from 75.79 to 93.53 ms. The implementation retains freshness and transaction checks.

Single-line staging took 61.22 and 54.95 ms. Unstaging 5,000 files took 65.30 and 78.41 ms. Against the [previous samples](#phase-8), this does not establish a sustained regression or a fix. Full batch validation and subprocess overhead remain. The registry, account, inspection, diff, mutation, remote and branch benches ran separately.

### History and graph

The generator adds a changing file, skewed timestamps and one extra parent every ten commits using fast-import. The extra parent is an earlier ancestor, so these merges stress edges but do not model a wide independent branch fan-out. The root is counted. Start includes the supervised config check, decoration preparation, tip input and process launch. The first page waits for topological output. Remaining traversal includes decoding and layout in batches of 128, discarding completed batches. Layout alone reruns the first 128 decoded rows. The last two columns measure an absent full-message search and the first path page including setup.

| Commits | Catalog ms | Start ms | First 128 ms | Remaining ms | Layout µs | Miss ms | Path ms |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1,001 | 29.86 | 8.11 | 11.52 | 4.79 | 18.21 | 23.71 | 26.20 |
| 10,001 | 27.66 | 7.92 | 36.19 | 31.51 | 18.79 | 60.58 | 113.48 |
| 100,001 | 25.51 | 8.32 | 335.08 | 308.84 | 14.58 | 355.10 | 453.71 |
| 1,000,001 | 34.99 | 7.34 | 3,756.41 | 3,514.26 | 17.88 | 4,053.07 | 5,650.46 |

At 1,000,001 commits, detail took 7.35 ms, root directory 12.60 ms, prefix lookup 16.87 ms, changed files 14.11 ms, a one-file diff 5.03 ms and eight uncached repeat detail calls 37.37 ms. An earlier run took 3.54 s for the first page. The main concern is Git's initial topology work. No commit-graph index was written by Flux. The maximum RSS reported by macOS time for the whole Cargo invocation was 810,516,480 bytes. This includes fixture generation and child processes and cannot be attributed to the cursor or desktop alone.

### Native checks

A separate default-feature debug app used a temporary HOME and isolated repositories. The large native fixture had 12,000 commits, skewed branch lanes with three-parent commits, detached HEAD, remote-tracking and local refs. A ps sample with 256 rows loaded showed 94,512 KiB RSS. Another large-view sample showed 98,656 KiB. These are point samples. There was no GPU frame timing or measured desktop peak.

Native sessions used targeted keystrokes, temporary in-process GPUI event dispatch and command calls. The temporary driver was removed. Checked both themes, narrow and wide windows, inspector resize, selection, search, scope changes, page boundary, a second merge parent, inline and split diffs, tree preview, tag create/delete, branch creation at an older commit, comparison, tab changes and external ref refresh. On quit with a paused walk the observed Git child exited. A separate uninstrumented launch exercised F3, /, message search and Enter into a read-only diff. Further uninstrumented runs covered a fixture with 701 branch refs, PNG preview, binary metadata, a 12,000-line addition and a rename shown as add/delete. The palette opened history and jumped to a short ID. After moving keyboard focus onto the persistent pane, Escape returned from the image comparison and F3 returned from a binary comparison to Working Changes. Native coverage of hostile objects, very wide graphs, multiple independent roots in one view and other platforms remains outstanding.

## Phase 10A

Apple Silicon macOS, Apple Git 2.39.5, optimized disposable fixtures. Run `FLUX_PROFILE=1 FLUX_MILLION=1 cargo bench -p flux-git --bench history`. Profiling explicitly writes a commit-graph only inside the temporary fixture. Normal application inspection does not maintain or write it.

For 1,000,001 commits, Git rev-list with a 128-commit limit took 3.564 s in date order and 3.723 s in topological order. After a 6.565 s fixture commit-graph build the topological probe took 14.82 ms. Catalog inspection took 38.18 ms and cursor startup 8.85 ms. Flux's indexed first 128 rows took 7.84, 9.33, 25.71 and 383.28 ms at 1,001, 10,001, 100,001 and 1,000,001 commits. Layout at the largest size took 18.29 µs. The raw probe omits formatting, the long-lived pipe and page parsing. These results implicate Git traversal initialization and ordering before rendering. The residual first-page cost is not fully isolated. Existing Git indexes help substantially. No new database or implicit repository maintenance was added. Replacing Git's unique abbreviations with fixed prefixes measured 485 ms in a separate loaded run and was reverted.

The 10,000-branch catalog including snapshot took 718.38 ms, against 709.79 ms in an earlier sample. Ref enumeration alone took 346.89 ms and the snapshot took 161.25 ms. Line staging was 68.59 ms and 5,000-path unstaging was 61.57 ms. Line staging remains slower than both Phase 9 samples. These isolated timings cannot establish a systematic regression. Registry, account, inspection, diff, mutations, branches and local remote benches were also exercised.

Run `cargo bench -p flux-git --bench advanced`. This sample excludes catalog setup. The stash fixture includes 20 untracked files. Replay uses an ordinary commit adding those files. Execution includes revalidation and recovery publication.

| Operation | Prepare ms | Execute ms |
| --- | ---: | ---: |
| Save | 599 | 844 |
| Apply with index | 421 | 610 |
| Drop | 181 | 300 |
| Cherry-pick | 296 | 484 |
| Revert | 302 | 476 |
| Mixed | 175 | 308 |
| Soft | 178 | 284 |

100 small HEAD reflog reads took 2.18 ms combined. Concurrent builds and tests increased save preparation to 1.79 s in a separate sample. Per-file hash subprocesses, tree enumeration and repeated checks warrant profiling before widening the limits. These are worker timings, not frame times.

The native debug run used an isolated macOS profile and disposable repository. A temporary GPUI event driver exercised sizing, themes, stash comparisons, apply, save and a confirmed revert. The final driver-free build reopened the same profile, opened Stashes with Shift+F3 and inspected recovery and verification via the keyboard palette. Both launches shut down normally. No frame-rate, crash-injection, live-provider, Windows or Linux results are implied.

## Conflict resolution on Apple Silicon macOS

Run `cargo bench -p flux-git --bench conflict`. One optimized disposable single-file run with Apple Git 2.39.5 measured 23.19 ms for snapshot plus inspection, 9.90 ms for stage reads and comparison, 7.58 ms total for 1,000 independent Both replacements on 14,310 bytes including string copies and 140.57 ms for staging and verification. This measures the region operation, excluding GPUI input, rendering and display latency. Two debug app resident memory samples were 109,920 and 98,144 KiB. Neither measures peak usage.

The accompanying suites measured 651 ms for the 10k branch catalog, 312 ms for the first 128 history rows on 100,001 commits, 51.38 ms for line staging and 78.37 ms for 5,000-file unstage (previous sample 61.57 ms). Repeat the slower unstage case on an idle machine before attributing a regression. Build activity varied across these samples.

## Private rebase benchmark

Run `cargo bench -p flux-git --bench rebase`. One optimized Apple Silicon macOS run with Git 2.39.5 reversed independent file additions and reworded the first output. Times in milliseconds include supervised Git calls. Publication repeats the calculation.

| Commits | Discovery | Preview | Checkpoint save + load | Publication |
| ---: | ---: | ---: | ---: | ---: |
| 2 | 0.83 | 407 | 34.68 | 582 |
| 8 | 2.05 | 800 | 11.03 | 980 |
| 16 | 3.94 | 1320 | 12.79 | 1524 |

The conflict benchmark repeated 1,000 replacements on 14,310 bytes in 7.58 ms. The 5,000-file unstage sample was 64.48 ms versus 78.37 ms in the previous run. These single runs do not establish a regression trend. The native debug process sampled 96,240 KiB RSS near a private stop. No peak, GPU or input-to-frame measurements. Keep the 64 KiB and 1,024-line limits pending larger document shaping and undo measurements.

## Historical investigation

Apple Silicon macOS, Git 2.39.5, optimized synthetic fixtures. Run `cargo bench -p flux-git --bench analysis`. Single samples in milliseconds by generated line count, including worker-side parsing but excluding GPUI rendering.

| Lines | Historical | Repeat | Working | Group | Follow | Directory | Count | Changed | Range |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|100|47.81|0.000334|46.87|0.0025|22.63|17.98|17.78|16.06|16.02|
|2000|79.29|0.000209|95.41|0.0427|28.13|19.67|19.37|19.48|18.58|
|12000|281.65|285.54|298.43|0.1617|24.57|16.83|18.44|23.79|18.32|

The first two repeats are cache lookups. The large file bypasses retention. Boundary validation took 52.21 ms, start 45.32, resume and rank 23.83, skip 65.13, checkout 254.95 and restoration 163.50.

With FLUX_PROFILE=1 on 100,001 commits the raw topological probe took 310.34 ms before fixture indexing and 10.83 ms after. Building the fixture index took 364.74 ms. Indexed Flux catalog inspection took 23.57 ms, first page 25.55 ms and layout 18.29 µs. The prior indexed first page measured 25.71 ms. No clear traversal improvement or regression in this sample. No implicit indexing. The million-commit case was not repeated. A native debug process sample reported 112,480 KiB RSS. GPU tracing required full Xcode and was unavailable.

## GitHub platform

The Phase 12A accounts benchmark measured 38.12 µs to load 100 accounts, 15 ns per resolution, 4.12 ms per switch and save, 5.87 ms to validate 333 synthetic pages of 30 and 0.497 ms to filter 9,990 records. Parsing increased from 1.90 ms for the old minimal payload with the addition of owner, identity, state validation and duplicate checks. The browser requests one page at a time. Measurements exclude network, vault and GPU latency.

## Pull request integration

Run `cargo bench -p flux-auth --bench reviews`. Apple Silicon release means on synthetic data were 37.42 µs for 20 summaries, 6.30 µs for 20 revision keys, 74.24 µs for ten 20-commit pages, 94.88 µs for ten 20-comment pages and 313.87 µs for 1,000 files across 50 pages. Preparing a 2,000-line patch and split alignment took 310.46 µs. Selecting 30 prepared lines took 43 ns. These exclude HTTP, storage and GPU work. The existing accounts benchmark parsed 333 pages in 6.25 ms versus 5.87 ms previously. Single runs do not establish a regression.

Debug macOS whole-process RSS in the simulated native harness ranged from 86,640 to 95,680 KiB across four screen launches. This is neither peak memory nor an isolated allocation measurement. GPU frame timing was not measured.

## Collaboration preview

Run `cargo bench -p flux-auth --bench collaboration`. On Apple Silicon the mean over 10,000 iterations decoding 20 cached synthetic topics, filtering and generating suggestions was 30.644 µs per page. No HTTP or rendering is included. The account benchmark parsed 333 pages in 6.11 ms. Twenty review summaries took 38.20 µs versus 37.42 µs previously. One run cannot establish a regression. Whole-process debug RSS samples from native simulated screens ranged from 82,224 to 96,624 KiB. No peak or frame-time measurement.

A follow-up run with the additional issue fields measured 31.967 µs per cached page, 6.15 ms for 333 repository pages and 45.16 µs for 20 review summaries. The latter increased from 38.20 µs. Workspace validation overlapped this run, so repeat in isolation before attributing a regression.

Repeating the two auth benches after the workspace suites finished yielded 28.986 µs per collaboration page and 18.425 µs per 20 review summaries. The variation warrants repeated sampling on an idle machine before drawing regression conclusions.

## Actions and releases

On Apple Silicon, `cargo bench -p flux-auth --bench delivery` measured 31.88 ms mean for sanitizing and matching 50,000 synthetic lines over 20 iterations and 25.45 µs mean for decoding a 28 kB note draft over 10,000 iterations. Reviewed synthetic 20-topic and 20-PR pages measured 31.73 and 45.52 µs respectively. These are CPU fixtures without network or rendering. One run does not resolve previous review benchmark variability. Whole-process debug RSS samples across native fixture launches were 73,712–94,768 KiB. These are snapshots, not peak usage. Frame times were not measured.

## Phase 13A worktrees

Run `cargo bench -p flux-git --bench worktrees`. A local Apple Silicon macOS release run used one small tracked file, warm filesystem caches and Git 2.39.5. Each list and single inspection value averages five runs. List includes Git discovery and subprocess time. Inspect reopens one entry using Gitoxide.

| Members | List | Inspect one |
| ---: | ---: | ---: |
| 1 | 7.45 ms | 1.06 ms |
| 11 | 10.72 ms | 1.08 ms |
| 51 | 12.08 ms | 1.07 ms |
| 101 | 16.65 ms | 1.02 ms |

Single observations for review and apply, including repeated preflight and postflight, were 50.76 and 81.15 ms for add, 31.06 and 51.01 ms for move, 36.46 and 54.92 ms for removal. Commit detail averaged 232 µs uncached and 208 µs with the immutable payload cache over 100 requests to the same catalog. This narrow test does not establish general speedup. A concurrent compilation run raised the 101-member list to 32.05 ms.

In separate native debug launches with a disposable profile, ps eight seconds after launch showed 95,360 KiB RSS with one empty repository, then 104,560 KiB with that entry and 96 small linked checkouts registered as tabs. Both samples showed 0.1% CPU. The second startup received the 96 checkout paths explicitly. These are individual samples with different fixture contents, not steady-state averages or per-worktree costs. The manager also displayed 101 entries at 1,000 × 689 and 840 × 590 logical window sizes. Inactive tabs do not create more monitors. Watcher overhead, native frame timing, GPU memory, large checkout cost and cross-platform performance were not isolated.

A repeat after the final changes gave 7.35, 14.14, 13.31 and 21.25 ms for discovery at 1, 11, 51 and 101 members. Single-member inspection ranged from 0.99 to 1.13 ms. Add, move and removal took 56.19/84.40, 32.99/51.56 and 30.26/52.35 ms respectively for review/apply. The preview means were 235 and 211 µs. Variation between runs warrants caution.

The existing suites also ran for accounts, delivery, reviews, collaboration, registry, inspection, mutations, diff, branches, remote, analysis, conflict, rebase, history and advanced operations. The inspection harness measured 10.33 ms warm median for five activations and 4.71 ms for clean native status on 5,000 files. Registry load and search averaged 26.51 and 3.55 ms for 10,000 entries. These samples do not establish a reproducible regression or rule one out.

## Phase 13B

Run `cargo bench -p flux-git --bench stacks`. The release harness creates eight local branches with one new file and one commit each, advances the base independently, adopts the branches, then times the stack operations. Open starts with a repository snapshot in memory. Publication includes revalidation, original-tip protection, object creation, the prepared transaction, postflight and profile save. These are single wall-clock observations on Apple Silicon with Git 2.39.5 during development. Other validation was running. They are neither percentiles nor budgets.

| Operation | Elapsed |
| --- | ---: |
| Open and inspect catalog | 24 ms |
| Health of eight members | 399 ms |
| Private replay | 1.86 s |
| Local publication | 2.82 s |

An earlier run before the last reachability and validation checks observed 0.75 s preview and 1.82 s publication. The runs were not controlled for load. Measure subprocess overhead and batch ancestry queries before increasing limits. Keep every publication check even if a preview is cached.

A separate native debug smoke test loaded 64 stacks with 996 memberships from an isolated generated profile and real local refs. Most refs shared one tip. The last page of a 16-member stack was selected by keyboard. A single ps sample showed 94,128 KiB resident for the whole process. This does not measure incremental or peak stack memory, frame time or the cost of replaying 996 branches. No GPU timing or controlled cross-version regression study was performed.

## Hosted stacks

Run cargo bench -p flux-auth --features stack-fixtures --bench hosted. Eight real local members with in-process provider replies on Apple Silicon took 318 ms aligned, 543 ms partial, 408 ms base mismatch and 361 ms pending in a single development run. An earlier run ranged from 288 to 310 ms. These include local inspection and exclude internet latency. The local eight-member stacks bench recorded 22 ms open, 316 ms health, 1.10 s preview and 2.48 s publication. No controlled regression or frame-time study.

## Phase 14 ancestry inspection

The [first readiness increment](production-readiness.md) batches commit verification and reduces merge-base queries. Apple Silicon macOS, optimized build, milliseconds. The baseline is one pre-change run. Updated columns are medians of three successive runs after excluding a run that overlapped workspace testing. These are local measurements with simulated provider replies.

| State | 8 before | 8 updated | 16 updated |
| --- | ---: | ---: | ---: |
| Aligned | 309 | 88 | 148 |
| Partial | 333 | 89 | 144 |
| Base mismatch | 299 | 89 | 149 |
| Pending | 333 | 87 | 146 |

Eight-member local health took 342 ms before and 107 ms after in individual runs. The latter run measured 22 ms open, 1.11 s preview and 2.49 s publication. Timings are sensitive to system load. A concurrent run reached 587 ms at sixteen members. Do not use these samples as fixed CI thresholds or predictions of live service performance.
