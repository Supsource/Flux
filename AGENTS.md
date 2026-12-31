# Working on Flux

Read README.md, docs/architecture.md and docs/development.md before changing boundaries. Check the current request against docs/roadmap.md. Finish only the requested increment. Leave unrelated edits intact.

## Invariants

- Build native Rust with GPUI. Keep support for macOS, Windows and Linux. No web frontend, mandatory account, cloud dependency or telemetry.
- Keep GPUI types in flux and flux-ui. Express application decisions in framework-independent Rust. Keep filesystem, process, network and credential handling behind narrow operations. Extract crates when a real consumer needs a boundary.
- Keep render and input paths cheap. Use GPUI background tasks for I/O and CPU work, then return owned results to the foreground. Use weak entity handles for view-scoped work. Cancel stale jobs and reject late results. Bound parallelism and retain task handles when cancellation matters.
- Read docs/git-engine.md. Use flux-git for all Git work. Keep gix and Git subprocesses out of views. Verify semantics with standard Git. Isolate CLI fallback, pass arguments directly, check exit status and preserve non-UTF-8 paths. Never log secrets, tokens, remote URLs or file contents.
- Protect the working tree, index, refs and untracked files. Never discard changes implicitly. Serialize conflicting writes, recheck state before mutation and design recovery before shipping destructive actions. Never test writes in the contributor's repository.
- Use Path and PathBuf, platform directories and safe replacement of settings. Preserve invalid or newer data. Keep secrets out of preferences.
- Prefer explicit ownership, typed errors and structured tracing. Handle recoverable errors without unwrap or expect. Avoid unsafe code, warning suppressions, speculative interfaces, fake data and inert controls.
- Use workspace dependencies and commit Cargo.lock. Verify version-specific APIs, native build requirements and redistribution terms before upgrades. Keep Flux MIT. Respect upstream licenses.

## Repository work

- Keep inspection local and read-only, including temporary filesystem probes. Preserve ownership checks, isolated configuration and the ban on external filters, hooks, remote requests and interactive helpers. Document any explicit backend changes.
- Reuse the GPUI worker boundary, structured flux_git::Error categories and generation checks. Cancel stale operations, release watchers off-thread and coalesce invalidations. Avoid repeated metadata and working-tree scans. Keep repository input out of diagnostics.
- Use isolated fixtures from crates/flux-git/tests/support. Check status against NUL-delimited Git porcelain, record integrity before and after and test watcher feedback loops. Run cargo test -p flux-git and rerun benchmarks for performance changes.
- Present repository state with the shared design system and clear text for each column.

## Library and mutation boundaries

- Read docs/repository-management.md. Keep the registry framework-independent. Use stable IDs, canonical engine locations and native paths. Preserve distinct linked worktrees. Registry labels are never authoritative Git data.
- Persist only local organization and session state. Preserve malformed or newer files, serialize atomic saves and regression-test migrations. Keep gallery and tests away from real user storage.
- Route explicit Create and Clone through flux-git::provision. Validate destination, ownership, source and branch. Require opt-in for existing or nested initialization. Never overwrite files, recursively delete partial output or turn Remove from Flux into a disk operation.
- Keep Git options allowlisted and credentials out of messages, URLs, storage and diagnostics. Preserve host and TLS verification. Keep templates, submodule recursion, external filters and interactive helpers disabled. Test cancellation, child cleanup and collisions with local fixtures.
- Bind asynchronous results to the correct generation and repository. Release watchers and jobs on close. Bound cached snapshots and concurrency. Restore only the active tab eagerly and revalidate suspended state on activation. Benchmark registry search, switching and inspection when changing these paths.

## UI engineering

- Read docs/design-system.md and inspect crates/flux-ui before adding controls. Compose existing controls first. Extend shared APIs for demonstrated reuse and keep feature-specific state in flux.
- Use semantic Theme and Git colors, Type roles, spacing and dimension tokens. Define new values centrally. Draw icons with explicit foreground colors. Preserve both themes and System mode.
- Provide stable element IDs, accessible names, focus rings, keyboard activation and visible non-color state cues. Trap overlay navigation, handle Escape and restore focus. Keep command entries and shortcuts aligned with executable actions.
- Keep the gallery development-only and isolated from persisted settings. Exercise new UI in both themes, at minimum width and at high DPI. Check pointer and keyboard paths. Compare actual renders to docs/screenshots and update baselines intentionally.
- Run gallery tests and all-feature Clippy in addition to the normal checks. Avoid eager large-list rendering and per-frame disk access.

## Before handing off

Add focused tests for behavior and failure cases. Use isolated temporary directories. Run all five commands in docs/development.md. Launch the real app after UI or lifecycle changes, exercise input, resize and shutdown, and check logs. Report actual results, skipped platforms and remaining risks. Update docs when behavior or workflows change. Label future work clearly.

## Working changes

- Read docs/diff-engine.md and docs/working-changes.md before changing review. Reuse flux_git::diff and the shared edit script. Resolve HEAD, index and disk independently. Keep GPUI out of retrieval, comparison and highlighting.
- Treat paths, objects, source, grammars and image inputs as untrusted. Keep limits and explicit fallback states. Never run repository filters, hooks, drivers, scripts or network fetches to preview content.
- Keep reads, diffing, navigation indexing, search, parsing and decoding off the UI thread. Virtualize rows. Cancel old work, validate identity and generation, and invalidate on every snapshot replacement. Do not use timestamps alone as cache keys.
- Use semantic Git tokens in both themes. Test compact layouts, split alignment, source copying, rapid switches, pathological inputs and repository integrity. Run normal UI tests as well as all-feature tests because gallery replaces the production workspace. Rerun the diff and inspection benchmarks for performance-sensitive changes.

## Local writes

Read docs/repository-mutations.md, docs/staging.md and docs/commits.md. Keep every mutation in flux-git. Use the shared design system for explicit review and confirmation. Run all Git, hashing and filesystem work off the UI thread.

Treat every cached snapshot and selection as stale until revalidated. Check ownership, location, active operation, HEAD, index and affected endpoints under the appropriate Git locks. Preserve unrelated staged, unstaged and untracked content. Never override a lock, silently widen a selection, execute repository code or overwrite a newer edit. Report cancellation, publication, partial effects and uncertain outcomes separately. Explain recovery scope, storage, retention and failure before introducing destructive actions.

Test only in isolated disposable repositories and profiles. Compare index entries, disk bytes, refs, trees and history against standard Git. Exercise stale inputs, competing writers, failure cleanup and tab changes. Run both default and all-feature suites. The gallery omits production review.

## Process and profile reliability

- Read docs/process-supervision.md and docs/compatibility.md before changing Git execution. Every production Git child must use flux-git's private process supervisor. Keep typed commands, explicit directories, isolated environments, concurrent bounded drains, deadlines, cancellation, process-tree ownership and redacted errors. No shell interpolation, general-purpose runners or credential-bearing diagnostics.
- Protect the prepared ref transaction. Stop before commit or report an uncertain post-send outcome and reinspect. Never retry an ambiguous mutation automatically. Test failing and noisy children, descendants, timeouts, cancellation and lock replacement.
- Hold the production profile lock for every profile writer. Serialize atomic saves by revision and preserve unreadable state. Keep drafts outside Git and the registry, keyed by worktree and subject to the save preference. Never log drafts, recovery records or Git streams.
- Check conversion changes against exact staged Git blobs and untouched disk/index entries. Keep unsupported formats and executable filters blocked. Preserve separate engine and desktop CI. Report actual platforms tested and distinguish native, harness and benchmark measurements.

## Optional authentication

- Read docs/authentication.md, docs/credentials.md and docs/security/authentication.md before editing account operations. Keep Git identity, transport and hosting separate. Never require an account or touch a vault or network at startup.
- Use flux-auth for provider operations and approved OS storage. Keep the resolved numeric ID immutable through each job. Validate host, protocol, path and returned identity. Never fall back to a different account, plaintext, arbitrary commands or external helpers.
- Preserve least privilege and the shared Git supervisor. Keep grants, codes, headers and helper output out of URLs, argv, environment variables, metadata, traces and screenshots. Do not derive Debug for secret-bearing types.
- Use isolated fixtures and mock services. Exercise wrong-host, cross-account, cancellation, rotation and storage-failure paths. Live testing requires specific authorization and disposable resources. Describe actual platform and provider evidence. Never infer production readiness from mocks.

## Remote operations

- Read docs/remote-operations.md and docs/security/remote-operations.md. Route all remote work through flux_git::remote on background workers. Revalidate the snapshot and effective fetch or push destination before resolving an account. Keep user choice explicit, local work offline and stage reporting honest.
- Preserve shared writer exclusion, process supervision, transport isolation and bounded output. Never execute arbitrary helpers or bypass required hooks, host checks, branch protection or provider permissions. Never log remote URLs, server output or credentials.
- Keep fetch, integration, publication and tracking distinct. Preserve staged, working, ignored and untracked files. Never automatically merge, stash, rebase, force, prune or retry uncertain operations. A lease must include the single reviewed branch and exact immutable old ID. Verify the remote after uncertainty.
- Test with isolated bare remotes and competing clones. Verify real refs, checkout bytes, stale leases, partial outcomes, per-tab routing and both themes. Never use personal remotes for write tests. Repeat the remote benchmark after changes.

## Branches, comparisons and merges

Read docs/branches.md, docs/branch-comparison.md and docs/merging.md. Keep branch work in flux_git::branches. Pass explicit full ref identities and reviewed object IDs. Never pass user revision syntax. Revalidate current and source refs, repository, worktree occupancy, operation state, index, hooks, signing and conversion policy before publication. Share leases, checkout checks and supported Git transaction semantics. Preserve unrelated staged, working, ignored and untracked data. No forced checkout, automatic stash, implicit network or automatic rollback.

Keep direct and merge-base semantics distinct. Invalidate stale comparisons. Keep comparison mode read-only throughout render, shortcuts and command handlers. Recompute merge plans, verify the exact tree and parent order and block conflict-producing or ambiguous execution. Preserve the profile verification requirement before remote publication, including across restart and linked worktrees.

Use the existing design system. Run expensive work on cancellable workers, guard results by generation and keep worktree drafts local. Test using isolated profiles, linked worktrees and disposable refs. Compare actual trees, bytes and history with Git. Exercise both themes and narrow layouts. Run the branch bench and document unsupported cases and unverified platforms.

## History and local tags

Read docs/history.md, docs/commit-graph.md and docs/tags.md. Reuse flux_git::history and the shared diff viewer. Keep traversal, object retrieval, searching, graph layout and comparisons on workers. Bound rows, frontiers, caches and parallel work. Cancel obsolete jobs and reject late results across tabs. Preserve a single cursor's ordering and lane state across pages. Identify content with immutable object IDs. Branch and tag labels do not define ancestry. Draw only supported parent edges and distinguish shallow boundaries from original roots. Never invent a child or connect across filtered rows.

Do not check out files, trigger a network request or resolve credentials for inspection. Keep the existing worktree, index, hook, signing, transaction, lease and stale-state checks on every write. Require explicit tag confirmation and use the raw expected ref value on deletion. Test merges, octopus histories, unrelated roots, pagination, missing objects, filters, races and cancellation in isolated fixtures. Check both themes and inspect real native captures.

## Advanced operations and recovery

Read docs/advanced-operations.md, docs/stashes.md and docs/recovery.md. Use typed requests and revalidate exact worktree, refs, objects, index and disk inputs. Respect locks and retain unrelated work. Use the shared worker, history and diff infrastructure. Preserve repository trust boundaries and offline behavior.

Protect recovery objects before publication. Maintain explicit retention limits and exact-value retirement. Distinguish rejection, late cancellation, partial effects and uncertainty. Never blindly retry, remove another writer’s locks or initiate destructive recovery. Use isolated Git differential tests, inspect actual refs and reflog bytes and document unsupported cases.

## Conflicts and interrupted operations

Read docs/conflict-resolution.md, docs/merge-editor.md and docs/interrupted-operations.md. Reuse flux_git::conflict and the native editor including for future rebase work. Inspect real unmerged stages with operation-specific labels. Keep typed requests, Git locks, repository trust checks and fresh conflict identity verification before publication. Preserve unrelated manual edits and active recovery refs. Never automatically discard, resolve or retry an uncertain operation. Distinguish drafts, disk saves and staged results. Bound documents and undo, keep expensive work on workers, test with isolated repositories and document unsupported behavior.

## Interactive rebase and commit editing

Read docs/interactive-rebase.md, docs/commit-editing.md and docs/rebase-sessions.md. Separate typed planning from execution. Pin full object IDs, validate the exact linear range, branch, destination, worktree and clean state again before publication. Keep preview objects and index private. Protect original history first, preserve active records and never retry uncertain writes or perform destructive recovery automatically. Respect Git sequencer ownership. Never execute external todo instructions, arbitrary editors, repository commands or hooks. Keep the shared conflict engine, protect manual drafts, validate source identities and preserve stale text for review. Run Git, persistence and expensive work off the UI thread. Never silently publish rewritten history or weaken remote verification and explicit leases. Test rewrite effects, linked worktrees, cancellation, restart and recovery in disposable repositories and profiles. Describe limitations explicitly.

## Investigation and bisect

Read docs/historical-analysis.md, docs/blame.md and docs/bisect.md. Reuse the shared engine, immutable IDs and actual Git ancestry. Keep inspection read-only and bounded on cancellable workers. Label partial searches, heuristic renames and copies, and distinguish attribution from verified authorship. Compare against standard Git in isolated fixtures and document unsupported cases.

Use typed decisions. Recheck the candidate, session and worktree before classification. Never infer a test result or execute repository scripts. Protect the original ref before checkout. Preserve active recovery records across interruptions and isolate linked worktrees. Test dirty state, cancellation, ambiguous outcomes and exact restoration.

## GitHub platform

Read docs/github-integration.md, docs/github-app-setup.md and docs/github-publication.md. Keep provider logic in flux-auth and reuse its typed client. Bind jobs to explicit account and immutable repository IDs. Validate destinations before sending credentials. Keep permissions minimal and distinguish reported user roles from effective grants. Never follow untrusted API links, log private metadata or authorize operations from stale cached information.

Keep local startup offline. Bound requests and cached rows, cancel stale jobs and avoid UI-thread I/O. Require explicit review for each hosted mutation. Preserve submission records, inspect uncertain outcomes before retry and maintain independent Git transport reconciliation. Use deterministic fixtures and isolated profiles. Report native vault tests, simulated API tests and authorized live provider evidence separately.

## Pull requests and reviews

Read docs/pull-requests.md, docs/code-review.md and docs/pull-request-merging.md. Use flux-auth's shared client and typed worker requests. Bind results to the verified account, repository number, pull ID and both revision tips. Treat provider content as untrusted. Never execute code, follow response URLs, log drafts or synthesize missing patch lines. Preserve original side, line, path and commit coordinates across native layouts. Keep incomplete patches read-only and stale drafts separate. Bound parsing, storage and rendering.

Require explicit confirmation and durable reservation before writes. Verify provider state after submission and preserve uncertain receipts. Never retry blindly, substitute newer commits, bypass server policy or infer approval from viewed files. Merge with the exact expected head. Keep checkout, publication and local sync separately authorized. Test mock provider payloads, races, rejection, cancellation, missing context and both themes. Report live validation separately.

## Issues, discussions and activity

Read docs/collaboration.md, docs/issues.md, docs/discussions.md and docs/notifications.md. Reuse the shared session, conversation types and reservations. Keep explicit numeric account and repository IDs and recheck node identity and revisions. Use documented endpoints and verify credential compatibility and permission boundaries per operation. Never substitute credentials or invent provider state. Keep local Git usable offline. Label local activity separately from the GitHub inbox.

Keep network and persistence on cancellable workers. Bound responses, pagination and cache sizes. Preserve private drafts across failures and disconnects. Treat all provider text as untrusted and never fetch linked content automatically. Keep private text out of logs, receipts, preferences and captures. Reconcile uncertain writes before any retry. Exercise isolated fixtures, both themes and stale jobs. Report simulated evidence separately from live authorization and provider validation.

## Actions, releases and repository settings

Read docs/github-actions.md, docs/workflow-logs.md, docs/releases.md and docs/repository-settings.md. Reuse flux_auth::Service::deliver and explicit account, repository, workflow, run, attempt, job, tag, release and asset identities. Verify current endpoint grants and provider state. Require separate review and durable reservations before each hosted write. Never conflate request acceptance with completion. Preserve ambiguous receipts, inspect the provider and never retry automatically.

Keep local startup offline. Use bounded background work and cancel stale results. Treat workflow files, log content, provider URLs, filenames, archives and artifacts as untrusted. Never execute them, forward authorization across redirects, log signed URLs or persist private logs. Validate origins, sizes, file snapshots, digest and destination. Never extract automatically or overwrite an existing download, tag or asset. Keep local and hosted refs distinct. Preserve local drafts and never auto-publish. Keep administration read only until per-operation authorization, review and reconciliation exist. Exercise hostile fixtures, uncertainty, identity changes, cancellation, both themes and performance limits. Live testing requires explicit disposable resources. Report simulation separately.

## Worktrees and parallel development

Read docs/worktrees.md and docs/parallel-development.md. Keep the canonical common directory (family) separate from the individual Git directory (checkout) and the verified root. Treat registry associations as hints. Keep HEAD, index, working files, drafts, conflict buffers and recovery records scoped to the checkout. Coordinate shared refs and stashes through the common writer lease. Share only verified immutable objects keyed by family and full ID. Never share mutable snapshots. Keep watchers, caches and status scans bounded and off the UI thread.

Use flux_git::worktrees and the supervised Git backend. Preserve standard checkout protections. Recheck membership, links, active operations, locks, source, destination and contents before execution. Require review and an exclusive intent. Preserve uncertain outcomes and reconcile against Git before retry. Never automatically remove, prune, force, drop a branch, recursively clean a destination, execute setup scripts or copy credentials or environment files. Protect ignored, untracked and unrelated content and active recovery data. Test in isolated families and profiles with concurrent changes, stale reviews, independent drafts and real Git comparisons. Document unsupported cases and actual native evidence.

## Local stacks

Read docs/stacked-branches.md, docs/restacking.md and docs/recovery.md. Keep dependencies explicit and profile-local. Compare observed ancestry independently. Preserve the recorded original parent boundary. Never guess ranges from current refs. Use typed plans, shared private replay and native conflict handling on cancellable workers. Bound catalog, preview, checkpoint and recovery resources.

Protect all original tips before materializing history. Verify every expected input and backup, preserve unrelated branches and reject affected checkouts in every worktree. Never leave an index or working tree behind a moved branch. Keep Git publication separate from filesystem and metadata saves. Reconcile uncertain outcomes before retry. Never push rewritten history automatically. Preserve local Git interoperability. Test with disposable profiles, external amendments, competing writers and linked checkouts. Record unsupported cases and actual native evidence.

## Hosted stacks

Read docs/stacked-pull-requests.md and docs/stack-synchronization.md. Keep explicit local dependencies and original parent boundaries authoritative for local work. Preserve worktree isolation and offline interoperability with Git. Keep hosted associations separate and bind every call to the selected account, stable provider repository ID and exact reviewed endpoints. Never renew a rejected lease silently, auto-push rewritten history, auto-retarget, overwrite descriptions or reattach stale review drafts.

Persist intent before sending. Separate atomic Git effects from provider mutations. Inspect uncertain results before any retry. Never roll back successful steps automatically, retire active recovery evidence or publish private recovery refs. Bound records, caches and requests. Keep network and expensive Git work on cancellable workers. Test with isolated Git and provider fixtures. Report simulation separately from production verification.
