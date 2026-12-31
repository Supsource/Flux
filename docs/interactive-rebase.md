# Interactive rebase

Open History with F3. Select the oldest commit **to include** and press R or use Space → Interactive rebase. A saved session for this worktree takes precedence over a new selection. Review the original base, branch and positions. The left number is the original position, the right number is the replay position. Execution runs oldest first.

The default destination is the selected commit’s parent. To transplant onto another local or remote-tracking tip, copy its full commit ID from History and paste it into Onto. The existing objects must have exactly one merge base with HEAD equal to the displayed original base. This pins a commit and never follows a moving branch or fetches. Select 1–16 consecutive unsigned single-parent commits ending at the attached local HEAD. Exclude roots and merges. No flattening or merge preservation.

## Keyboard and review

With planner focus, ↑ and ↓ select. K and J move a commit earlier and later. P picks, W rewords, E pauses for message editing, Q squashes, F fixes up and D drops. Autosquash proposes exact subject matches. See [commit editing](commit-editing.md). Escape returns from a field to planner focus. S saves a private plaintext checkpoint. Save before switching views or closing. Enter computes the preview or continues a pause. Confirmation is a separate focusable button. Tab to it and use Space or click it.

Review the full destination, order, messages, original and proposed IDs, paths, result tree and local author information. Publication can invalidate collaborators’ history. The warning applies to every plan because local tracking data cannot prove a commit is unpublished. No push, force operation, branch deletion or tracking update occurs.

## Backend and constraints

The public entry point is `flux_git::advanced`. Call Catalog::rebase, edit Rebase.rows (Todo with an Instruction) and onto, then pass Rebase::request to Catalog::prepare. A Preview with a Pause cannot execute. Supply Rebase::answer and prepare again. For an explicit skip mark that row Drop and recompute. Only execute an unpaused, reviewed Preview. The desktop does this work off the UI thread through the History worker and existing writer gate.

Gitoxide reads commits and identities. Supervised Git checks merge bases and replays each parent-to-source change over the running tree with read-tree in a private index. One unmerged regular 100644 text path with all three stages can use merge-file and the shared region editor. The original parent, rebased history and replayed change are distinct. Use 1, 2 or 3 for the next unique block’s left, right or both choices. Manual editing, selection, clipboard and undo use the same document control as the merge editor. Remove all markers. Continue recomputes the sequence and can pause again. Skip requires a second confirmation and drops the whole commit. Abort requires confirmation and discards planner state and its checkpoint. The original checkout remains in place throughout planning.

Git write-tree and commit-tree construct exact results in temporary object storage for preview. On confirmation Flux takes the writer lease, repeats validation and materializes the same objects, checks preview equality, locks the index, protects the old tip and uses the existing prepared ref transaction and checked checkout. See [sessions](rebase-sessions.md) before recovering from an interruption.

The supported subset uses Git plumbing to avoid arbitrary sequence editors, todo execution, repository scripts and intermediate checkout. It does not reproduce every [git rebase](https://git-scm.com/docs/git-rebase) strategy. Require complete SHA-1 history, Git 2.39+, an eligible identity, clean index and checkout including ignored files, ordinary supported paths, no active operation, no competing checkout or locks and the [advanced operation policies](advanced-operations.md). Unsupported edits include empty steps, dropping every commit, ambiguous ancestry, signing requirements, file splitting, binary or multi-path conflict stops and arbitrary todo commands. Ordinary Git can handle additional cases outside Flux.

[Planner](screenshots/rebase-planner-dark.png) · [Reword](screenshots/rebase-light.png) · [Review](screenshots/rebase-review.png) · [Summary](screenshots/rebase-summary.png)

## Verification and design references

The focused tests compare a transplant against a separate standard Git rebase for each output tree, author, author date and subject. Additional fixtures verify the protected tip, branch isolation across linked worktrees, repeated conflict stops and checkpoint deletion. A pre-rebase hook appearing after review blocks execution. Flux never executes the hook.

The compact action list takes cues from [Lazygit](https://github.com/jesseduffield/lazygit) and [JetBrains](https://www.jetbrains.com/guide/java/tips/interactive-rebase/). The review boundary draws on [GitKraken](https://help.gitkraken.com/gitkraken-desktop/interactive-rebase/) and [SmartGit](https://docs.smartgit.dev/latest/manual/gui/branch/rebase-interactive). Git’s [sequencer](https://github.com/git/git/blob/master/sequencer.c) has its own execution and recovery state. The private planner never imports these instructions.

[Restored checkpoint](screenshots/rebase-resume.png) · [Second conflict](screenshots/rebase-conflict-dark.png)

## Native check on macOS

In an isolated Apple Silicon profile, a saved reordered plan with a reworded message reopened after relaunch. The two actual replacement IDs matched the preview and the recovery ref retained the old tip. A second plan produced consecutive text conflicts while the checkout stayed clean. After restarting, the saved first result returned in the editor. Confirming Abort removed that checkpoint and left the branch and checkout unchanged. The compact capture uses an 830 × 650 point window with the sidebar hidden. These checks do not establish Windows or Linux behavior, complete pointer coverage, or recovery from a machine failure mid-publication.

[Compact light appearance](screenshots/rebase-compact.png) · [Confirming abort](screenshots/rebase-abort.png)

## Historical investigation

Finish [bisect](bisect.md) before rewriting its original branch. A moved tip can invalidate restoration. Bisect never replays commits.

## [Local stacks](stacked-branches.md)

The planner reads profile dependencies on its worker and warns about unchanged descendants. A single-branch rewrite never implicitly includes those descendants. Inspect them afterward with F1.
