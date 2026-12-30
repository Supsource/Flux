# Authentication threat model

Protect access and refresh grants, temporary device secrets, clipboard codes, user identity, repository names and local files. Trust the OS account and its store, the installed Flux binary, maintained Git, OpenSSH, PATH, browser, certificate roots and GitHub.com. Treat repositories, redirections, API fields and helper requests as untrusted.

| Risk | Control and remaining exposure |
|---|---|
| Lookalike host or redirect | API and verification URLs are fixed HTTPS. Rustls uses WebPKI roots. No HTTP redirect or pagination link following. Git account clones require exact canonical github.com HTTPS owner/name.git with no userinfo, query, encoding or port. Git validates TLS separately. Enterprise proxies and custom trust chains can fail. |
| Wrong account or stale callback | Numeric ID comparison on each authenticated workflow, explicit immutable selection, serialized refresh, generation checks and cancellation on overlay change or shutdown. A request already sent cannot be recalled. A write already underway may complete after cancellation. |
| Device phishing | Display the user code only during the attempt. Browser opens a fixed GitHub page. Never approve someone else's code. Copy is voluntary and clipboard synchronization can retain it. Esc stops local polling, without invalidating a grant already approved remotely. |
| Secret leakage | Grant and credential types have no Debug. Raw success buffers, device secret and owned token strings use zeroization on drop. Sensitive authorization headers and fixed error categories keep provider text out of diagnostics. Never enable HTTP body tracing or share raw dumps. TLS, serializers, Git, OS buffers, allocator copies, clipboard and crash dumps can retain bytes. Complete erasure is not guaranteed. |
| Malicious repository, helper or process | Isolated Git environment, temporary HTTPS home, cleared helper list, fixed helper executable and command, disabled redirects, exact request check and one-use socket inside a private directory. Kernel peer PID must belong to the live supervised Git process group. Only socket and executable paths are passed through the environment. No token in argv, URL, file, command configuration or inherited environment. Code running as the user or inside a trusted process remains a threat. |
| Store failure, local manipulation or crash | No plaintext fallback. Separate profile and client namespaces. Verify identity even after reading a stored token. Metadata has no integrity signature. Backups, local attackers or malware can expose account relationships or damage data. A revoked or lost grant needs reconnection. |
| Resource exhaustion | Single account job, bounded payloads and pages, deadlines, conservative polling and supervised Git subprocess groups. OS unlock prompts and synchronous DNS or I/O can outlast cancellation. Blocking work runs off the UI thread. |

## Release gates

Use synthetic data first. Exercise denied and cancelled device flows, rotation, malformed responses, hostile destinations, group rejection, cleanup, missing storage and offline startup. Then use only an explicitly authorized disposable GitHub installation and repository for real sign-in, private clone, redirect rejection, revocation and scope checks. Inspect local configuration, logs and process diagnostics without printing credentials. Test the credential store and process isolation on each OS. Do not enable Windows account transport until a supervised, access-controlled equivalent is validated. Never use unrelated accounts or modify global helpers for testing.

## GitHub platform

[Hosted operations](../github-publication.md) validate owner, repository number and name at the relevant boundary. URLs derive from validated names. Ignore arbitrary links in API fields. Treat numeric associations, user data, local submission markers and even hashed destination names as sensitive metadata.

## Pull request integration

Render provider prose as bounded plain text. Never open embedded URLs or log reviews. Verify immutable identity, both tips and the provider patch before inline submission. Treat [drafts and receipts](../code-review.md) as sensitive.

## Private conversations

Account and repository numbers isolate archives. Disk readers and backups can expose content after revocation. Clear local data before disconnecting. Never copy credentials into browser links or fetch embedded resources. See [threats and limitations](../collaboration.md).

## Delivery threats

Never transmit vault material to redirect destinations. Review [storage policy](../workflow-logs.md). A private job log can contain unmasked secrets and a saved release draft contains plaintext. Revalidate the selected numeric identity and repository before any online review or submission.
