# Compatibility and verification

Flux targets macOS, Linux and Windows. This matrix describes the tested subset. A clean build alone cannot establish safe filesystem or graphical behavior.

| Platform | Evidence for Phase 7A | Remaining checks |
|---|---|---|
| macOS 15.5 arm64, Apple M2 | Rust 1.101.0, GPUI 0.3.0, Apple Git 2.39.5, Cargo suites, fixture repositories, native application | Other OS versions and filesystems, sustained profiling |
| Linux | CI job defined, no local build or run | Toolchain, graphics stack, watcher, non-UTF-8 filenames, process groups, exchange rename and recovery |
| Windows | CI job defined, no local build or run | MSVC, native window and picker, clipboard, paths, ACLs, monitor, editor, Job Object cleanup and shutdown |

Gitoxide 0.91.0 handles inspection and creation without installed Git. Require maintained Git 2.30+ for clone and 2.39+ for local writes. The engine uses absolute PATH entries. Gitoxide and Flux apply their own ownership checks on roots and metadata. Git's safe.directory list cannot override them.

| Repository or input | Support |
|---|---|
| Ordinary owned SHA-1 worktrees | Supported for documented local operations |
| Unborn and detached HEAD | Supported with limits on undo and history retention |
| Linked worktrees | Distinct indexes and drafts. Common config, refs and process-local writer lease |
| SHA-256 | Inspection, stage, unstage and initial commit tested. Other combinations unverified |
| Bare | Metadata only |
| Shallow | Local shallow clone tested. Missing history limits ancestry checks |
| Sparse checkout or sparse index | Partial reads only. Config and sparse-index guards block unsupported writes |
| Split index | Read behavior depends on Gitoxide. Raw link extension rejected on writes |
| Reftable | Unsupported. Custom ref storage is outside the write policy |
| Partial clones, promisor remotes, missing objects | No repair or lazy network access. Configured promisor formats excluded from normal writes |
| Submodules | Limited status and gitlink inspection. No recursive management or staging submodule rows |
| Conflicts and active Git operations | [Resolution](conflict-resolution.md) for bounded regular files, restricted single-operation finish, external rebase inspection only. Disk replacement targets macOS and Linux. Only Apple Silicon macOS exercised for this increment. |
| Native paths | NUL-delimited Git entries. Unix opaque-byte conversion tested. APFS rejected invalid UTF-8 on disk. Linux disk case awaits CI. Display may be lossy |
| Executable bits, symlinks | Unix mode and link-target staging tested. Restoration excludes links and hardlinks. Windows parity unverified |

## Conversions

The viewer displays raw disk bytes and Git blob bytes. Whole-file stage can remove CR before LF under explicit text or eol rules. Explicit -text takes precedence. Tests compare six combinations of text, eol=lf, eol=crlf, -text and binary with core.autocrlf true, false and input, with core.safecrlf=false. Where enabled, safecrlf checks are left to Git. Automatic classification, unspecified text with active autocrlf, text=auto, ident, encoding transforms, LFS filters and arbitrary conversion programs remain restricted. Partial operations and restoration require byte-compatible endpoints. Flux does not synthesize checkout line endings based on core.eol. See [Git attributes](https://git-scm.com/docs/gitattributes).

## Windows restoration

Disabled. [ReplaceFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew) with a backup is a candidate for existing files. Validate handles and volume/file identities across the entire parent chain, reject reparse points, use a no-replace path for missing files, retain displaced bytes and check ACLs and streams. Test sharing violations, concurrent rename, read-only files, interrupted replacement and record consumption on real Windows filesystems. No delete-then-copy fallback.

## Hook and signing decisions

Index operations refuse configured hook paths, hook configuration and detected post-index-change hooks. Commit operations reject recognized commit/ref hooks and required signing. Signed tips cannot be amended. No hook or signer runs in the current implementation.

Future support needs separate user authorization for a canonical repository, resolved hook directory, executable and reviewed version. Invalidate approval on changes to config, symlinks, executable or script. Run only approved programs under dedicated supervised policies with deadlines, output caps and cancellation boundaries. Hooks can edit messages, the index or disk. Reinspect all affected inputs before publishing and surface partial effects. Never silently skip a required hook.

For GPG and SSH signing, authorize the executable and key identifier independently of repository config. Prefer an OS agent and its secure prompt UI. Never collect passphrases in arguments, environment, logs or draft storage. Verify the signed object before ref publication. A missing agent, timeout, failure or cancellation must prevent unsigned fallback. See [Git hooks](https://git-scm.com/docs/githooks) and [signing configuration](https://git-scm.com/docs/git-config). These are design constraints for later work.

## Phase 7B checkpoint

- macOS 15.5 arm64, Apple Git 2.39.5. Native Keychain insertion, replacement, retrieval and deletion passed with synthetic data. Real Git credential fill and broker policy tests ran separately. Native Flux cloned the public octocat/Hello-World repository by HTTPS into an isolated directory. The local provisioning suite also passed.
- A temporary GPUI driver exercised light and dark account screens, missing registration, simulated device and expiry states, default switching, persisted preferences, links, filtering, clone selection, narrow/wide windows and shutdown in a simulated pending state. No real account was authorized. Browser approval, live rotation, private clone, SSH server authentication, real vault denial and network interruption still need supervised checks.
- Linux Secret Service and Windows Credential Manager are target-specific adapters. Neither OS was built or run locally. CI definitions include both. Linux Unix-socket peer credentials require runtime checks. Windows authenticated cloning is disabled pending a protected equivalent. No registry or profile migration across OSes is promised.

## Phase 7C checkpoint

Tested with Apple Git 2.39.5 on macOS 15.5 arm64. Native local bare operations, a public anonymous HTTPS fetch, mocked identity and token tests and isolated Keychain round trips are separate from live hosted authorization. No registered app or authorized private test repository was supplied. Live OAuth, authenticated GitHub access, actual rotation, SSH and remote platform-specific errors remain unverified.

Remote transfers require a supported complete working repository, ordinary SHA-1 refs, a complete index and compatible configuration. Linked worktrees share the writer domain. Shallow, promisor, custom refspec, mirrored, rewritten, included and ambiguous configurations are restricted. See [transport trust](security/remote-operations.md). Linux and Windows remain unverified locally. Existing CI jobs cover both by definition only. No CI run was triggered. Windows Job Objects and Credential Manager still need native tests. Account-bound Windows transfers remain unavailable.

## Phase 8

The [branch subset](branches.md) requires Git 2.39+, SHA-1 commit identities and UTF-8 ref names. Checkout accepts ordinary UTF-8 paths under the conservative pull policy. Comparisons require complete history and bounded command output. Unsupported configurations, partial histories and ambiguous bases restrict [merges](merging.md). Native captures and local runs cover Apple Silicon macOS only. Windows and Linux branch validation, hosted authorization, production token rotation, live SSH and Windows authenticated transport remain outstanding. No CI was dispatched.

## [Commit history](history.md)

The history catalog requires Git 2.39+ and UTF-8 refs. The SHA-256 fixture checks catalog inspection, traversal, jump, root detail and changed paths. SHA-256 tags, reflogs, comparisons and advanced writes are outside the verified subset. Bare and shallow fixtures have engine coverage. Missing parents, unsupported object storage and incomplete clones can restrict inspection. No implicit fetching, signature verification or remote tag operations. Native testing covered Apple Silicon macOS only. Windows and Linux CI, production GitHub authorization, live SSH, token rotation and authenticated Windows transport remain outstanding.

## [Advanced local operations](advanced-operations.md)

Apple Silicon macOS with Apple Git 2.39.5 was exercised using disposable worktrees. Advanced writes require a supported SHA-1 local branch and regular files. No new Windows or Linux evidence. Hard reset and general conflict workflows remain unavailable.

## Interactive rebase

Private replay supports bounded linear SHA-1 histories on the current Git baseline. Native validation for this increment was on Apple Silicon macOS only. External sequencer execution and content splitting are unavailable. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

[Bisect](bisect.md) requires complete ancestry and supported SHA-1 checkout semantics. [Blame](blame.md) requires bounded regular text. Tested locally on Apple Silicon macOS with Git 2.39.5. Windows and Linux remain unverified for this increment.

## GitHub platform

The [GitHub platform](github-integration.md) was exercised on Apple Silicon macOS with synthetic provider replies and an isolated native Keychain entry. No live authorization or API writes were tested. Windows and Linux remain unverified here. Windows authenticated Git transport remains disabled.

## Pull request integration

Phase 12B was tested using synthetic GitHub replies on Apple Silicon macOS. No hosted review or merge was sent. Windows, Linux, live installation grants and queue enforcement remain unverified.

## GitHub collaboration

GitHub.com only. REST issues and GraphQL discussions were exercised against fixtures on macOS arm64. Live GitHub access, enterprise deployments, Windows and Linux remain unverified. [Notification compatibility](notifications.md).

## Delivery preview

[Actions](github-actions.md) and [releases](releases.md) have macOS arm64 native fixture evidence. Live GitHub, enterprise servers, Windows and Linux were not validated. The existing url 2.5.9 workspace dependency is now used directly in flux-auth under MIT OR Apache-2.0.

## Linked worktrees

Worktree tests and captures were run on Apple Silicon macOS with Git 2.39.5. Windows and Linux runtime behavior remains unverified. Writes target ordinary SHA-1 checkouts. Repair is limited to one provable external linked move. No automatic pruning, forced deletion, cross-volume copy or detached removal is offered. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

The supported write path uses local SHA-1 branches, Git worktree porcelain and prepared ref transactions. Development validation used Apple Git 2.39.5 on arm64 macOS. Linux and Windows runtime coverage remains outstanding.

## Hosted stacks

[Hosted stacks](stacked-pull-requests.md) target GitHub.com over HTTPS and same-repository linear chains. Local bare remotes and simulated GitHub responses were exercised on Apple Silicon macOS. Windows, Linux and live hosting remain unverified.
