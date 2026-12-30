# Visual commit editing

Open the [planner](interactive-rebase.md) on the oldest included commit. Each original ID must occur exactly once. Moving a row changes the base of later patches. Recheck the order after moving grouped actions.

| Action | Result |
| --- | --- |
| Pick | Apply the original change and message with its original author |
| Reword | Edit the message in the planner and retain the change |
| Edit | Pause at this step for an explicit message amendment before replay |
| Squash | Combine this change with the preceding surviving output and append the original message with a blank line |
| Fixup | Combine changes and keep the previous output message |
| Drop | Omit the entire commit and its patch |

Squash and Fixup require a prior output. They keep its author. Autosquash recognizes exact earlier unambiguous Pick subjects following fixup! or squash! and moves the matching commit after its target group. Review the suggested actions before confirming. There is no fuzzy matching. Editing file contents at an Edit pause, staging partial changes and splitting a commit remain unsupported.

The original author name, email and date are used for independent picks. The local committer creates replacements. Messages must be nonempty supported text up to 64 KiB. A final newline may be added. IDs can change even for unchanged patches. The preview shows proposed IDs. The verified completion view shows the old and new tip and each mapping. Folded commits share an ID and dropped commits have none. These mappings are view-local. The durable journal retains the prior tip and target.

Rewriting a published branch can disrupt collaborators. Coordinate separately before publication. To recover, select the original tip in Recovery and create a new branch there. This preserves the current checkout. Restoring unrelated working files, undoing remote effects and automatic reset are outside this guarantee.

## [Local stacks](stacked-branches.md)

An ordinary amend can invalidate a recorded parent. Inspect the child and explicitly preview its suffix. The old parent object must still be available.
