# Reviewing GitHub changes

Start from a [verified pull request](pull-requests.md). With the panel focused use / to search the list, O for overview, C for conversation, R for reviews, I for inline comments, K for commits, F for files and M to focus the composer. Up and Down select files on the loaded page. Tab and Shift+Tab traverse controls. Escape cancels a confirmation or returns focus from a field before closing. Use the pointer for exact line ranges. Save before leaving. Unsaved text is transient.

## Source and coordinates

The provider's pull comparison is authoritative. It typically represents the merge base to head, not a direct diff of the two branch tips. Flux does not infer a merge base from filenames or replace missing data with working-tree bytes. The hosted projection shares native GPUI virtualization, line styles, typography and Git colors with the local viewer. It uses its own hunk parser because provider patches do not supply full blob endpoints. Local staging and mutation controls are unavailable.

Select a changed file, switch between Unified and Side by side, then select one numbered line or a contiguous range on one side within a single hunk. Aligned rows map back to original patch indices. Additions and context anchor on RIGHT, deletions on LEFT. Select context on the right in split mode. GitHub receives the current path, commit_id, line and side plus start_line and start_side for ranges, following the [review comment API](https://docs.github.com/en/rest/pulls/comments). The worker rereads the file page, validates the range and checks the revision before sending. No whitespace changes, local folds or guessed offsets participate. Viewed markers are transient and revision-specific.

Each response is capped at one MiB. Each patch is limited to 256 KiB, 4,096 rows and 4,096 bytes per row. Hunk counts and total changed lines must agree. Binary, missing, oversized and inconsistent patches disable inline posting. A syntactically complete partial response cannot prove full context. The maximum selectable range is 100 rows. Long text may be clipped. Use GitHub for full context.

## Discussion and submission

Post comment creates a conversation message. Inline posts one anchored comment immediately after confirmation. Reply targets a verified root comment on the same pull. The inline page groups available replies by parent ID. Parents can be on another page. A different commit or missing position is labelled older or unavailable. Resolved state cannot be inferred from REST comments. Standard suggestion fences have a read-only preview. No suggestion is applied.

Submit review, Approve and Request changes use [explicit review events](https://docs.github.com/en/rest/pulls/reviews) on the selected head. Review the account, repository, pull, commit and text. A review summary does not bundle previously posted inline comments. Self-approval and self-requested changes are blocked. GitHub determines actual permissions. Viewing all files never implies approval. Provider pending review management, thread resolution, editing, deletion, batch submission, automatic remapping and GraphQL are outside this subset.

## Drafts and receipts

Save draft persists one message and optional range per pull. The private profile holds a separate plaintext temporary-file replacement scoped to registration, account, repository and pull ID. The record contains revision, path and timestamp. The maximum is 64 KiB per draft and 128 drafts per account/repository namespace. Save and delete are local operations for a connected account. Reopening requires online verification. Restore is explicit. A changed revision permits reading or deleting the old draft without attaching it to newer lines. Save does not submit. Submission does not delete. Remove sensitive drafts before disconnecting. Plaintext relies on user profile protection and may be included in backups.

Before sending, Flux reserves a record for the operation fingerprint. Lost responses remain uncertain and identical requests are blocked across restarts. The worker verifies returned IDs, author and content against follow-up reads. Inspect GitHub before trying any changed request. See [recovery](pull-request-merging.md). No general provider idempotency is implied.

Native simulations show [files](screenshots/pr-files.png), [split view](screenshots/pr-split.png), [multiline selection](screenshots/pr-inline.png), [replies and suggestions](screenshots/pr-threads.png), [draft](screenshots/pr-draft.png), [submission](screenshots/pr-submit.png) and [revision warning](screenshots/pr-stale.png).

## Conversation boundaries

Issue and discussion comments share session and submission infrastructure with pull reviews. A discussion reply cannot serve as a line review. [Drafts](collaboration.md) are stored separately.

## Workflow context

Follow [Actions](github-actions.md) from Checks for an exact head. A check annotation is provider output, separate from a review comment.

## Hosted stacks

Opening Files, reviews and checks from a stack requests the inspected PR revision. Recheck both tips after retarget or restack. Never transfer approval or stale inline drafts between revisions.
