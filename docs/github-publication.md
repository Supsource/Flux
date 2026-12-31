# Publishing and forking on GitHub.com

These are provider writes. Only use a registration enabled for [repository creation](github-app-setup.md) and a destination you control. Provider behavior is mock-tested. Live release validation remains open.

## Publish a local repository

1. Open a repository on a committed branch without an active Git operation. Open Accounts, select the intended user and choose Publish. Enter a new repository name and explicitly choose private or public review. Public metadata is visible to everyone. There is no default selection.
2. Review the personal owner, account number, destination, visibility, local path, branch and tip. Confirm **Create empty repository** to send a single creation request. Flux rechecks the account and local HEAD. No branch is pushed in this step. There is no staging, commit, initialization file, automatic remote edit or working-tree upload.
3. On verified success, copy HTTPS from the overview. In **F4** add an unused remote name and check the exact URL. Never replace an existing remote to complete publication. Verify the installation includes the new destination and use Accounts → Links to check and save its identity.
4. Use the separate [remote workflow](remote-operations.md) to review the committed branch, tip, remote and tracking choice. Explicitly confirm publication. Verify the resulting remote branch and upstream. Anyone with repository read access may see published history, including deleted content in older commits. Review the entire reachable history first.

The supported sequence is manual between stages. Organization creation, repository descriptions during creation, bundled pushes and automatic tracking are outside the current flow.

## Fork

Open a public repository belonging to another owner and choose Review public fork. Check the exact source number and the personal destination. The source is rechecked before submission. GitHub may accept a fork before it is accessible. Flux checks the resulting number, owner, visibility and parent on a subsequent read. Allow time for creation and installation access. A repository metadata response alone cannot prove Git objects are available. Clone separately and add upstream through F4 only if desired. Private forks, custom fork names and organization targets are unsupported.

## Recovery

The worker writes a synced no-clobber submission marker before the POST. The profile filename incorporates a digest of the account and case-normalized destination name. This is not encryption. A definitive rejection removes the marker. An ambiguous response keeps it. A valid creation response replaces the marker with a numeric receipt before the follow-up GET. Repeating the same reviewed request with a receipt performs verification only. A bare marker blocks another POST even after restart. These records are local to the profile and registration. Preserve them. Avoid competing writes from other clients.

After cancellation, loss of connectivity or a missed response, inspect the account in GitHub and reload Browse. Check the exact destination, owner, visibility and fork parent. A missing result may indicate delayed creation or insufficient permissions. Without a receipt Flux cannot prove which operation created an object. There is no automatic expiry or in-app override of an unresolved marker. A crash before sending may therefore reserve an unused name. Do not delete records to force a retry.

Creation, local configuration, push and tracking have independent outcomes. If configuration fails, preserve the hosted repository and review the local remote list. If push fails or is uncertain, verify the remote tip before another attempt. If tracking fails after a successful push, repair tracking separately. Flux never deletes hosted objects as rollback.

Simulated native examples show [visibility selection](screenshots/github-visibility.png), [creation review](screenshots/github-review.png) and [fork review](screenshots/github-fork.png).

## Pull request integration

Publish the head branch separately before [creating a pull request](pull-requests.md). Creation compares two existing GitHub branches and never pushes local commits.

## Releases

Repository creation, Git publication and [GitHub Releases](releases.md) are independent operations. A draft release does not authorize a branch or tag push.

## Hosted stacks

Creating a repository is separate from publishing a member into an existing project. See [one-head transport and PR creation](stack-synchronization.md).
