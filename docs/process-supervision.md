# Git process supervision

## Callers and ownership

Only flux-git builds Git commands. `cli::Git` selects a native executable in an absolute PATH directory. The host must supply a trusted PATH. The public surface exposes version and ref-format probes, provision requests and typed mutation plans. There is no shell command API. `process.rs` is private, independent of GPUI and synchronous. Use it on an existing worker.

The CLI, clone adapter and mutation backend each construct an explicit working directory, OS arguments, stdin and environment. `Running::start` starts a subprocess under an owner guard, polls cancellation and deadlines, and drains both streams concurrently. `run` is the single-response convenience path. Clone retains its checking, cloning and validation stage notifications. Local writes show indeterminate progress and support a cancellation request. The external editor is a separate user-launched application. Its fixed launcher and validated file argument do not go through the Git supervisor. Flux does not kill an editor containing user work.

## Budgets

| Policy | Deadline | Captured stdout |
|---|---:|---:|
| Version and reference probe | caller limit, internal version check 5 s | 4 KiB |
| Index, attributes and config | 120 s per process | 64 MiB |
| Commit objects, tree and ancestry | 180 s per process | 8 MiB |
| Reference protocol | 30 s to prepare, fresh 30 s after sending commit | 4 KiB |
| Clone | 1 hour | 64 KiB |
| Remote transfer and verification | 1 hour | 8 MiB |

Repository creation is native. Check cancellation between steps. There is no subprocess deadline for a filesystem call. Remote checkout uses the commit budget. Interactive signers remain unsupported. An overall deadline covers silent Git operations. A quiet checkout can be legitimate, so there is no separate silence timer. OS process startup itself can block. The deadline begins before spawn and is checked once control returns. End-to-end time can include multiple commands, cleanup and refresh.

Two reader threads per child drain 16 KiB blocks through a shared eight-event bounded channel. Stderr is counted and discarded, with an 8 MiB traffic limit. Oversize output fails the operation. This bounds retained process output, not all downstream allocations. Most commands receive EOF. Index records, attributes and commit messages use rewound anonymous files. Only small, bounded reference protocol messages use a live pipe.

## Isolation

- Clear inherited environment first. In particular, callers cannot redirect Git with inherited GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE, injected command config, external diff or editor overrides. No user-controlled shell fragments are interpolated.
- Probes disable system and global config, optional locks, prompts, pager and transport. Inspection itself uses isolated Gitoxide.
- Local plumbing uses the validated Git directory and root, a private index, home and platform essentials. Git reads system, user, repository and applicable worktree configuration and includes. Config reads inspect hook and signing policy. Other commands use an empty hook path. Disable automatic maintenance, fsmonitor, replacement objects, lazy fetching and transports. No external filters or textconv commands are requested. See [compatibility](compatibility.md).
- Explicit cloning permits only the selected protocol, trusts the host executable search path and can use the existing SSH agent. Git system/global settings and credential helpers are isolated. SSH uses a fixed noninteractive command with strict host checking. Do not embed credentials. No recursive submodules, local hardlink optimization or inherited templates.
- Errors carry categories, an exit code or I/O kind. Never record command lines, captured streams, config values, URLs, messages, recovery bytes or paths in diagnostics.

## Stop and publish

The normal poll waits up to 5 ms for pipe events. Cancellation and errors unwind through the owner. On Unix each child leads a new process group. Flux observes exit with waitid and WNOWAIT, retaining the leader PID until group cleanup. Early teardown sends TERM, allows roughly 50 ms, then targets the group with KILL and waits for the leader. A successful leader also triggers cleanup of remaining group members. On Windows command-group 5.0.1 uses a [Job Object](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects) with kill-on-close. Windows operation remains unverified. Detached descendants that escape the group, OS-level uninterruptible waits and abrupt application termination remain limitations.

A failed clone can leave output. Inspect its isolated destination before retrying. An interrupted private index or object write can leave unreachable objects. There is no automatic replay.

Index publication syncs a candidate, checks relevant inputs and lock ownership again, then renames and verifies. A prepared [reference transaction](https://git-scm.com/docs/git-update-ref) checks the expected old value, locked HEAD target, repository state and index lock. Cancellation is honored before the commit request. Once that request starts, cancellation is deferred. A timeout, broken acknowledgement or failed verification becomes an uncertain outcome. Refresh and inspect before continuing. See [mutation guarantees](repository-mutations.md).

## Tests

Run `cargo test -p flux-git process::tests`, `cargo test -p flux-git --test provision` and `cargo test -p flux-git --test mutations`. Test subprocesses use the test executable with fixed modes, closed stdin and isolated working directories for filesystem effects. Include both Windows and Unix runners when changing cleanup.

## Explicit GitHub clone

The supervisor services a nonblocking Unix listener between process polls. The broker checks kernel peer group membership and grants one exact HTTPS host/path request. A private temporary directory owns the socket. The fixed helper invokes the current executable in credential mode before GUI startup. Only get can request a grant. Store and erase have no persistent effect. Git tracing and inherited helper configuration stay cleared. Credentials never enter the supervisor's output buffer through this channel. The broker drops on completion, spawn error, cancellation or timeout. A connected request has 300 ms socket I/O timeouts. Diagnostic drains classify selected SSH and HTTP failures from individual chunks without retaining raw bytes. See [credentials](credentials.md).

## Remote publication

Transfer uses the same owner, drains and credential broker as clone. The private supervisor returns bounded stdout alongside failure to classify Git push porcelain without displaying server messages. Preserve the distinction between a rejected ref and an ambiguous interrupted write. Fetch imports into temporary refs and publishes reviewed old values in one update-ref batch. Once reference publication or checkout begins a fresh uncancelled token protects that Git step from UI cancellation. Deadlines still apply. See [reconciliation](remote-operations.md#cancellation-and-recovery).
