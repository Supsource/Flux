# Git engine and read-only inspection

## Explicit provisioning

The provision request exposes run for ordinary creation and clone, plus run_with for a single-use account credential. Both share destination checks, the write lease and process supervisor. The engine rechecks the exact destination before accepting the [credential](credentials.md). Gitoxide creates local repositories and validates both workflows. The typed clone operation uses the installed Git executable discovered by the CLI adapter, direct arguments, isolated configuration, restricted protocols, a private working directory and a cancellable child. See [repository management](repository-management.md) for destination checks, authentication, partial output and recovery. Local mutations use a separate typed API.

## API and backend choices

`flux-git` is a synchronous Rust library. Run it on a worker. The desktop binary owns scheduling and display. Applications can use this sequence without GPUI.

```rust
use flux_git::{Cancel, Options, Repository, Result, Snapshot};
use std::path::Path;

fn inspect(path: &Path, cancel: &Cancel) -> Result<Snapshot> {
    let repo = Repository::open(path, cancel)?;
    repo.snapshot(1, Options::default(), cancel)
}
```

| Module | Responsibility |
| --- | --- |
| repository | Ancestor discovery, validated open, metadata, snapshot assembly and HEAD recheck |
| model | Flux-owned values for locations, refs, commits, operations and changes |
| status | Combine tree-to-index and index-to-worktree deltas by native path |
| watch | Monitor lifetime and coalesced invalidation signals |
| cli | Installed Git capability and ref-format probes, dedicated clone transport |
| process | Private supervised execution, independent pipe readers, deadlines, cancellation and process groups |
| mutation | Reviewed writes, private indexes, guarded ref updates and recovery |
| provision | Destination checks, Gitoxide initialization, optional files and result validation |
| lib | Public exports, cooperative Cancel and structured Error |

[Gitoxide 0.91.0](https://docs.rs/gix/0.91.0/gix/) (MIT OR Apache-2.0) supplies the core repository snapshot reads. Default features are off. We enable sha1, sha256, status and parallel. A thread-safe handle shares the object store and each operation creates a thread-local handle. No history walk, remote transport or speculative blob preload is involved. Status may read changed contents for hashing or rename matching. Flux does not apply index updates from the iterator.

The optional `cli::Git` looks for a native executable in absolute PATH entries. The host must provide a trusted PATH. Its public probes are version and check-ref-format. Provisioning separately uses the executable for clone. Version extracts a numeric triplet under the C locale and exposes a porcelain v2 capability estimate. Ref validation requires a refs/ prefix and uses the exit code. Arguments go directly to the executable with an explicit working directory, closed stdin, a cleared environment, disabled interactive prompts, protocols, pager and optional locks. [Shared supervision](process-supervision.md) drains both pipes, counts and discards stderr, bounds stdout and owns process teardown. Setup, spawn and cleanup can exceed the supplied execution deadline. There is no general-purpose command runner or automatic fallback. Git status can invoke configured clean filters, so the only CLI status comparison runs in isolated tests and benchmarks.

## Discovery and trust

`discover` canonicalizes an existing file or directory and checks its ancestors. It stops on a Git directory, Git file or bare metadata candidate. Invalid markers stop the search. `Repository::open` validates the candidate with isolated, strict gix options. Symlinked .git markers are refused. The selected path itself may resolve through a symlink. Flux checks ownership of the marker, root, git directory, common directory and worktree where present using gix trust checks. Reduced trust is refused. The policy is deliberately stricter than [Git safe.directory](https://git-scm.com/docs/git-config#Documentation/git-config.txt-safedirectory). Flux does not import personal or system exceptions, including wildcards, or change those files.

Repository configuration is data. We read local remote names and branch mappings without exposing URLs. Configuration consumers requiring trusted sections receive only Flux API overrides. In particular we do not enable repository drivers. The in-memory core.symlinks override avoids gix creating a probe link in the worktree under a custom configuration filter. It assumes link support on Unix and disables it on Windows. This can differ from unusual checkout settings. Regression tests check for transient directory changes, filter execution and changes to tracked files, index, HEAD, refs and config.

No inspection operation requests writes, network access, hooks, external helpers, filters or diff tools. This is a local reader, not a filesystem sandbox. Git files, linked worktrees, submodules and alternate object stores may reference other local paths. Ownership checks cannot eliminate concurrent path replacement. Large or corrupt metadata can consume resources. Review gix behavior and rerun integrity tests on every dependency or feature change. The separate [mutation API](repository-mutations.md) requires explicit intent and additional checks. Snapshot index fingerprints bind plans to the reviewed index. Git 2.39+ supplies plumbing for those writes.

## Snapshots and status

`Location` records canonical root, optional worktree, Git and common directories, native name and kind. Identity uses the per-worktree Git directory. Linked checkouts can share refs while retaining distinct identities. `metadata` returns unborn, attached or detached HEAD, full hexadecimal object IDs, first nonempty commit line, direct local/remote-tracking/tag refs, remote names and configured upstream pair when present. Symbolic aliases are omitted from the ref list. Annotated tags point at tag objects. Operation markers report merge, rebase, cherry-pick, revert, bisect and mailbox sequences according to gix precedence.

`status` returns a Summary and optional sorted FileStatus rows. Index and worktree columns are independent. A doubly edited path contributes to both counts. Conflicts count once in a separate bucket. Untracked files have their own count. Clean paths are implicit. Bare snapshots omit status. Native path bytes stay intact where the platform permits. The UI uses lossy display conversion and escapes control and bidirectional formatting characters.

Defaults enumerate individual untracked files, respect repository ignore rules, skip ignored entries and detect staged renames. Options allow ignored enumeration, disabling rewrites, expensive staged copy detection and summary-only results. The latter saves the returned vector but still uses a transient ordered map proportional to changed paths. Unstaged moves appear as deletion and untracked content. Rename heuristics, empty files, local filters, global ignores, symlink settings and submodule ignore policies can differ from Git. Submodule details distinguish changed commit, tracked and untracked changes. Conflict stages are summarized. Sparse/split indexes, partial clones, reftable and recursive submodule edge cases have no parity guarantee. Missing objects are never fetched.

`snapshot` shares location and metadata with Arc. `refresh_files` reuses metadata for the same identity and recomputes status. Both recheck HEAD before returning. Files, index and refs can still change independently during a scan. A generation orders delivery, it does not represent an atomic filesystem transaction.

## Scheduling and failure handling

The desktop keeps one running inspection and one pending invalidation. Full refresh wins. Manual refresh, an idle open window regaining focus, or metadata events reopen the handle. A changed HEAD during a file refresh requests one full refresh. A changed location requires explicit reopening. Switching, closing and quitting signal cancellation. Discovery, reference iteration and status consumption check the token and gix receives its interrupt flag. OS calls and individual library operations can still finish later. Weak view handles and generation checks reject obsolete results. Watchers and retired snapshots are released on workers. The list renders visible rows only.

[notify 9.0.1](https://docs.rs/notify/9.0.1/notify/) (CC0-1.0) monitors non-overlapping worktree, common and private Git roots recursively without following links. Access events and object, log and hook changes are filtered from refresh signals. Index, HEAD, config, refs and operation files request full inspection. Other paths generally request status. Atomic flags bound the queue. The desktop polls every 100 ms with 160 ms quiet time and a one-second batch limit. Broad watches still cost resources and ignored build output can trigger scans. Excluding arbitrary directory names risks missing tracked files or negated ignore rules. FSEvents may coalesce changes, Linux inotify limits can prevent registration and network volumes can miss notifications. Watcher errors show a warning and manual refresh can retry. Use Refresh after suspected missed changes.

Errors retain safe categories, I/O kinds or process exit codes. Detailed backend text, URLs, filenames and stderr are excluded from logs. This limits diagnostics for malformed or unsupported metadata. Loading, watcher degradation and retry state belong to the shell. See [development](development.md) and [measurements](benchmarks.md).

## Technical references

[Git status](https://git-scm.com/docs/git-status) and [wt-status](https://github.com/git/git/blob/master/wt-status.c) inform the two columns and NUL-delimited differential tests. [Gitoxide](https://github.com/GitoxideLabs/gitoxide), [GitUI](https://github.com/gitui-org/gitui/tree/HEAD/asyncgit), [Desktop](https://github.com/desktop/desktop/tree/HEAD/app/src/lib/git), [rgitui](https://github.com/noahbclarkson/rgitui), [Lazygit](https://github.com/jesseduffield/lazygit) and [GitButler](https://github.com/gitbutlerapp/gitbutler) informed the separation of repository reads, scheduling, compatibility and views. No reference application source was imported.

## Selected-file comparisons

[Read-only comparisons](diff-engine.md) reuse Repository, Snapshot, FileStatus and Cancel. Request full status for selectable rows. Submodule status also records the observed checkout ID when Gitoxide supplies it. The desktop only requests ignored entries after explicit opt-in. Status reports changed paths independently of the selected comparison and its whitespace options. No staging API is exposed.

## Remote boundary

[Remote operations](remote-operations.md) use the full snapshot plus separate local Git configuration and ancestry probes. Remote inspection can spawn supervised local Git commands. Ordinary Gitoxide inspection remains independent of installed Git. The locked Gitoxide feature set provides refs and status without enabling network transport. Remote state retains the exact snapshot used for review. Rebuild it after any local or external mutation. A missing or incomplete graph must never become a fabricated zero count.

## Branch engine

Use [Catalog](branches.md) for local and remote-tracking refs. Gitoxide supplies snapshot checks and bounded object reads. Git 2.39+ supplies worktree-aware enumeration, revision counts, all merge bases, tree deltas and locking. Use pinned [comparisons](branch-comparison.md) and opaque [merge plans](merging.md) on workers. Branches never resolve credentials or request missing objects.

## [Commit history](history.md)

Catalog::walk streams topological Git output with pinned tips, a bounded channel and per-page timeout. Gitoxide reads raw commit and tag objects with size checks. Traversal uses Git's parent view and the inspector reads original parent headers. Keep those sources distinct at shallow boundaries. Run cargo test -p flux-git --test history for differential and integrity cases.

## [Advanced local operations](advanced-operations.md)

Use `flux_git::advanced` and the snapshot-scoped catalog. Gitoxide parses commit headers and reflog entries. Supervised Git computes trees and coordinates index and ref updates. No general revision or shell interface is exposed.

## Conflict workflows

Workspace groups unmerged index entries. Gitoxide reads stage blobs. Supervised Git handles merge-file, exact index plumbing and operation transitions. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Catalog::rebase reads pinned commits with Gitoxide. Supervised Git computes the merge base, private index transitions, textual merges, hashes and proposed commits. No sequence editor runs. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

The object layer supplies pinned historical data. Supervised Git supplies blame porcelain, rename similarity, line ranges, pickaxe and reachability ranking. Keep [bisect decisions](bisect.md) separate from read-only queries.

## Linked worktrees

flux_git::worktrees::Family uses supervised Git porcelain for membership and Gitoxide for actual checkout identity, status and content checks. prepare and apply share the mutation backend. Git owns administrative operations and backlinks. A listing alone cannot authorize a write. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Gitoxide supplies repository discovery, snapshot and ref freshness through the shared engine. The existing supervised Git adapter supplies catalog relationships, remote containment checks, private index and object plumbing, worktree occupancy and prepared update-ref transactions. This preserves the established Git comparison and replay semantics.

## Hosted stacks

The remote Member operation publishes a pinned local branch without switching HEAD. It shares the supervised transport and validates the full destination. See [publication constraints](stack-synchronization.md).
