# Local merge review

Select a source under **Shift+F2** and choose **Preview merge**. The target is always the currently attached branch. Set base only affects comparisons. Review both tips, incoming count, base and affected paths. Preview lists up to 30 paths. Review comparison shows the endpoint differences, which may differ from the proposed merge result. Reopen the preview after inspecting files.

`Catalog::preview` returns a Plan with pinned identities. It classifies already integrated tips, fast-forwards, clean three-way results and predicted conflicts. Unsupported states return an Issue. The conflict screen lists paths reported by Git without guessing a conflict type. A separate confirmed start is available for a restricted single-file conflict. See [interrupted operations](interrupted-operations.md).

A fast-forward uses the same eligibility and integration path as fast-forward pull. For divergence the engine invokes [git merge-tree --write-tree](https://git-scm.com/docs/git-merge-tree) using Git's default two-head strategy. Preview redirects object writes to a private temporary directory and reads existing objects via an alternate. Status runs against a temporary index. Preview creates temporary files and processes. It never publishes preview objects, refs or checkout changes.

`Catalog::merge` acquires the common writer lease and recomputes the plan. Clean divergence additionally requires a supported identity and nonempty editable local message. It recomputes the tree in the repository, checks equality with preview, creates a commit with commit-tree and verifies the tree and ordered parents (old target first, source second). The resulting commit is a descendant of the target. The shared fast-forward routine integrates exactly that ID, checks HEAD and reopens status. No editor, automatic stash, reset, push or fetch runs.

Supported checkout trees contain ordinary files. Refuse unsupported modes, gitlinks, symlinks, attributes, conversion rules, merge drivers, active operations, relevant hooks, required signing of a new commit, unusual index flags and dirty or ignored paths. Git identity comes from the existing commit policy. A merge message stays local and separate from ordinary drafts. Automatic strategy selection is deliberately narrow.

External writers can still race the final check. After a timeout, partial checkout or uncertain result, inspect HEAD, both refs, the index, status, reflogs and any operation state before deciding how to proceed. Unreferenced objects may remain after failed execution. Flux never promises multi-file rollback. Previous HEAD is a possible source for a new branch, never authority to move an existing one.

[Fast-forward](screenshots/branch-ff.png) · [Clean merge](screenshots/branch-three-way.png) · [Conflict](screenshots/branch-conflicts.png)

## [Commit history](history.md)

Selecting a merge in the timeline reads ordered parents. Choosing Base compares the commit tree with that specific parent tree. It does not replay the merge, calculate a conflict resolution or start a merge plan.

## [Advanced local operations](advanced-operations.md)

Replay uses three-tree index merges in a temporary index. It does not start a repository merge or leave unresolved stages for the user. This clean replay path has no merge mainline or conflict stop.

## Linked worktrees

Compare from Worktrees shows committed branch endpoints only. To merge, activate the destination and review the source in Branches. The normal checkout, branch and conflict checks still apply. See [worktree lifecycle and limits](worktrees.md).
