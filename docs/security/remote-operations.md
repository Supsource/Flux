# Remote transport trust boundaries

Read [authentication threats](authentication.md) and [operator recovery](../remote-operations.md) together. Trust the installed application, maintained Git, OS, executable search path, TLS roots, OpenSSH and the local user. Protect repository bytes and history, credentials, unrelated refs and the user's intended destination.

| Boundary | Protection | Residual risk |
|---|---|---|
| Configuration | Read local and effective settings. Reject includes, external remote or branch overrides, URL rewrites, unsupported extensions, mirror settings, unusual mappings and ambiguous endpoints. Execute an approved literal URL in an isolated bare directory. | The subset intentionally excludes some legitimate installations. Config reads may observe local includes before refusal. |
| Local server | Require an explicitly selected trusted, owned bare root. Reject server hooks beyond sample files and unrecognized config keys. | File transport invokes Git server programs locally. Ownership and preflight cannot establish trust in a malicious local owner. Inspect paths and do not approve unfamiliar bare repositories. |
| Network | Restrict each command to one protocol. Disable inherited credentials, system/global Git configuration, HTTP redirects, prompts and SSH configuration commands. Keep TLS and SSH host checks enabled. | No unknown SSH hosts, custom aliases, proxy commands or arbitrary helpers. Anonymous HTTPS still contacts the selected server and Git can advertise local object identifiers in negotiation. |
| Accounts | Resolve only an explicitly selected user for the canonical GitHub.com HTTPS path. Revalidate before lookup and transfer. Single-use broker checks process group and protocol, host and path. Separate push and fetch destinations are reviewed independently. | An authentication result cannot establish repository or branch permissions. A token can expire during transfer. Reconnect and reconcile before retrying. Windows account transport is disabled. |
| Local data | Reopen through Gitoxide, compare snapshot identity and refs, validate index stamp, use common-directory writer lease and guarded config and tracking publication. Suppress untrusted executable features. Require supported clean trees before integration. | Other programs can race filesystem checks or interrupt a checkout. Git may retain objects, reflogs or lock files. No multi-file rollback or atomicity across checkout, server, config and registry. |
| Publication | A single explicit commit and branch, no mirror, no broad defaults. Reject required pre-push hooks and unsupported signing configuration. Leased replacement requires a known reviewed old ID at the same fetch and push URL. Preserve Git and provider rejection. | A correct lease deliberately permits losing commits on that branch. Inspect history separately. Server-side hooks, policy and subsequent writers are outside Flux's control. |
| Interrupted operation | Bounded supervised subprocesses, redacted error categories, typed partial and uncertain outcomes, active workspace refresh and explicit remote verification. | Profile-local write-ahead records survive restart. Moving a repository or changing profiles can break the association. See [verification](../remote-operations.md#persistent-verification). Verify the exact branch before repeating a write after any ambiguous failure. |

No commit, username, credential, raw URL or provider response belongs in a diagnostic. Inspect transfer failures using controlled fixtures. Never weaken verification, swap credentials automatically or remove an existing Git lock to recover.

## GitHub platform

The GitHub picker revalidates the selected URL and numeric repository before credential delivery. Provider verification cannot lock a name across a later Git exchange. Saved hosting links are historical and must never bypass transport checks or pending publication reconciliation.

## Pull request integration

[Hosted merge](../pull-request-merging.md) has a separate submission marker and expected head. Never infer Git push authorization from a pull role or synthesize a local rollback.

## Hosting writes

GraphQL errors can accompany partial success. Revalidate the target and inspect GitHub after an uncertain response. Receipts suppress identical requests across launches. Provider revision checks leave a race before sending. See [recovery limits](../collaboration.md).

## Remote execution and releases

A rerun can execute untrusted remote scripts, incur charges or trigger deployments. Never infer safety from the workflow name. Recheck the attempt, permissions and repository state before sending. Treat uncertain writes as pending. Keep [release publication](../releases.md) separate from Git pushes and never replace tags or existing assets.

## Hosted stacks

Stack pushes use a single immutable source and validated heads destination. Reject mirror configurations and never advertise recovery refs as push sources. Revalidate both transport destinations before account use. See [synchronization](../stack-synchronization.md).
