# GitHub Issues

From the command palette choose Accounts, browse a linked GitHub repository and open Issues. The account and repository shown at the top are the target of every review. GitHub in your browser can have a different signed-in user.

## Discovery and editing

The [Issues REST API](https://docs.github.com/en/rest/issues/issues) returns mixed issue and pull rows. Flux excludes pull requests and duplicate nodes within a page, so a page can be short or empty. Choose Open, Closed or All, ordered by update time. Assigned to me and Created by me request open issues using the verified login and GitHub’s [assignee and creator parameters](https://docs.github.com/en/rest/issues/issues#list-repository-issues). Pages contain up to 20 source rows. Filter the current page with a title fragment, author, #number, label:bug or assignee:login. Use author:login for exact author matching, milestone:7 or a single-word milestone name, and created:2026-04 or updated:2026-04-01 for timestamp prefixes. Combine terms with spaces. Multiword label values and global GitHub search syntax are unsupported. Changing remote data can shift page boundaries.

Open a row to read the body, status, labels, assignees, milestone and paginated conversation. Use Refresh before editing. Create with a title and body, edit both, close or reopen, post a [comment](https://docs.github.com/en/rest/issues/comments) or edit your own comment. The worker checks the comment owner, revision and parent. Locked topics are conservative read-only targets. Review the proposed update before sending. GitHub makes the permission decision.

Labels and assignees replace **the entire set** with comma-separated names (up to 30, no embedded commas). Milestone takes the repository milestone number. Blank clears the field. The editor starts with the current milestone number when available. Use GitHub to edit labels containing commas. GitHub may ignore fields when permissions are insufficient. Flux checks the returned state by reading it again. Avoid partial lists or changes to metadata you cannot verify.

Flux has no template or form interpreter, relationship editor, delete, transfer, pin, lock, reaction or label/milestone administration. Use Open GitHub for these. A reference in prose does not establish a dependency.

## Development

With the matching active local repository and hosting link, propose a local branch at the reviewed commit. The editable suggestion uses the issue number and up to six ASCII title words. Review the name for sensitive information. Standard branch checks apply. A successful create can save the account, repository, issue number, node and starting commit alongside the full ref in local branch organization. Flux-managed rename/delete maintain this association. External ref reuse, profile loss or a failed settings save can leave it stale or missing. It grants no authority over a branch and creates no GitHub Development link.

Publish separately through F4. Propose pull request opens the existing same-repository form with a suggested head and editable title and description. The suggested description uses a neutral reference such as Related to #4. A unique matching association from the current loaded branch catalog takes precedence over the generated name. Branch management shows a local issue reference for matching saved account and repository IDs. Verify the actual published ref, especially after renaming. This does not insert closing keywords, create a branch, push or open a PR automatically. GitHub can interpret closing keywords added by an author. If the catalog is unloaded or several branches match, check the suggestion manually. Server-side issue linking remains open.

See [collaboration safety](collaboration.md) and [screenshots](screenshots/collab-issue.png). Provider behavior was tested with fixtures.

Native fixture captures include the [browser](screenshots/collab-issues.png), [820-point window](screenshots/collab-narrow.png), [milestone editor](screenshots/collab-milestone.png) and [issue-context PR composer](screenshots/collab-pull.png). The smaller window used explicit initial dimensions. The assignee and local branch handoff screens still need fresh capture and interaction coverage.

## Linked worktrees

When the active linked repository has a commit, Create worktree offers a proposed branch based on the issue and pins that commit. After verification the desktop records the local branch association with the issue identity. Association storage can fail separately from checkout creation. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stacks show an existing local issue number for a selected member only when the repository entry has the matching hosted account and repository IDs. No issue requests are made.

## Hosted stacks

The stack panel can surface a matching local issue association. It neither changes issue state nor inserts closing keywords. Review Markdown before submitting it to GitHub.
