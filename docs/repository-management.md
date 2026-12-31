# Working with repositories

Flux keeps one local library and one window. Open a directory, drop folders on the window, use **Open by path** in the palette, or pass one or more paths on the command line. The picker accepts several directories. Paths are inspected sequentially. Each successful open activates one tab. The last success stays active after a failed open. Opening a folder never initializes it.

## Finding and organizing projects

- Use the sidebar search and press Enter to open the first result. The sort button cycles through Recent, Favorites, All A–Z and Added. The chevron collapses the list. The sliders button manages groups.
- Right-click a repository or use **Organize repository**. Set a display name, toggle the star, choose or type a group, locate a moved checkout, or move a tab one position left. Clearing the name restores the folder name. Clearing the group ungroups the entry. Removing a group preserves its repositories.
- **Switch repository** accepts name, group and path fragments. It matches terms without case sensitivity, then tries ordered character matches. Exact substrings rank ahead of fuzzy matches. Favorites and recent usage break ties. Use the arrow keys, Enter and Escape.
- Closing a tab keeps its entry. **Remove from Flux** asks for confirmation and only changes local metadata. **Reveal in file manager** delegates to the platform. The last closed tab can be reopened during the current session.
- A warning icon marks a failed inspection. Retry by selecting the entry. Choose **Locate** and select the new location to rebind the ID after successful inspection. Flux never searches the disk for replacements or matches by display name. A repository at a new path cannot be proved identical by Git alone. Confirm the intended folder before choosing it.

| Command | macOS | Linux and Windows |
| --- | --- | --- |
| Open | Cmd+O | Ctrl+O |
| Create | Cmd+N | Ctrl+N |
| Clone | Cmd+Shift+C | Ctrl+Shift+C |
| Switch repository | Cmd+P | Ctrl+P |
| Next / previous tab | Ctrl+Tab / Ctrl+Shift+Tab | Ctrl+Tab / Ctrl+Shift+Tab |
| Close tab | Cmd+Shift+W | Ctrl+Shift+W |
| Reopen last closed | Cmd+Shift+T | Ctrl+Shift+T |
| Refresh | Cmd+R | Ctrl+R |
| Command palette | Cmd+Shift+P | Ctrl+Shift+P |

Additional palette actions include Open by path, Toggle favorite, Organize repository, Remove from Flux, Reveal in file manager and Toggle session restoration. Type the action name to narrow results.

## Create

Specify a parent directory, a single folder name and a valid initial branch. The destination preview combines the two path fields. Create defaults to main with no files. Click the template and license controls to cycle choices. The optional README uses the folder name. Ignore templates cover Rust, Node, Python, Go, Java and general desktop files. MIT and [ISC](https://opensource.org/license/isc) include placeholders for year and holder. Replace these before publishing.

For an existing directory, enter its parent and basename and explicitly select initialization in place. Nested initialization requires a separate opt-in and establishes independent history. Git administrative directories, existing markers and file collisions are rejected. Flux calls Gitoxide init_opts with isolated configuration, then creates requested files with exclusive creation. It never makes an initial commit.

## Clone

Use HTTPS, SSH, user@host:path or an existing local repository root. Supply a parent and unused folder name. Advanced options support an optional branch and depth one. Flux never recurses into submodules. Local clones use file URLs and the Git transport, avoiding hardlinks and enabling depth semantics. Choose a parent outside another repository.

The dedicated clone operation uses installed Git 2.30 or newer for checkout, transport compatibility and process cancellation. Install a maintained Git version. The worker checks its version, uses structured arguments with an end-of-options separator, a private working directory, a protocol allowlist, disabled templates and isolated Git configuration. No unrestricted command entry point is available. The standard Git process sets origin in the clone. The library file contains no source URLs. Avoid including credentials in URLs or paths. HTTPS userinfo, URL passwords, queries and fragments are rejected. Raw output stays out of diagnostics. Public HTTPS and non-interactive OpenSSH with an existing agent or default keys and pretrusted host keys are the intended workflows. SSH uses strict verification and ignores custom SSH configuration. Use Browse GitHub accounts for [explicit account selection](authentication.md). Git cannot prompt interactively. A successful account clone records the chosen numeric ID on the matching canonical repository when it opens. Under Accounts → Links select the current repository or individual remote names to assign or clear preferences. Inheritance is shown before any operation. SSH and non-GitHub hosts ignore these preferences. Removing an account preserves local paths, content and links. Reconnect or override the link when needed.

A spinner reports checking, initialization or transfer and final validation. Clone transfer and checkout share an indeterminate stage. A one-hour timeout and Cancel stop the child process group on Unix. Windows uses a Job Object under the [supervisor](process-supervision.md). Process-tree behavior on Windows remains unverified. Cancellation during init cannot interrupt an individual filesystem call or undo files already written. Normal window close during a write requests cancellation and keeps the window open until the user closes again. Forced termination may interrupt cleanup.

## Ownership and failure boundaries

The application accepts one provision request at a time. A process-local guard and exclusive destination creation protect new directories. An existing folder must be owned and explicitly selected. There is no distributed lock or filesystem transaction against an external writer changing a directory mid-operation. Use trusted destination parents. Git may clean its own failed clone. Flux never recursively deletes a destination. If a failure or cancellation leaves partial output, inspect the displayed destination before retrying. Only successful validation and a successful snapshot can register a new repository. See [inspection trust and limitations](git-engine.md).

## Library storage and runtime

`flux-core/src/registry.rs` uses monotonic IDs and engine-provided canonical roots and per-worktree Git directories. This deduplicates nested selections and symlinks, while linked checkouts remain distinct. The filesystem determines canonical spelling. Case aliases on unusual mounts and alternate hard-mounted paths may differ. Exact path reuse by an unrelated checkout cannot always be detected.

Storage uses `repositories-v1.json` in the platform local data directory. Serde preserves OS-native strings within a platform. The file records paths, aliases, groups, favorites, added/opened timestamps, sort and collapse preferences, tab order, active ID and restore preference. Availability, credentials, Git contents, progress and search terms stay out of the registry. The older layout files remain independent. A missing file means an empty library. Invalid JSON or inconsistent IDs disable registry writes for the session. Quit, back up the file and move it aside to start fresh. Writes use a synchronized sibling temporary file and atomic replacement. A revision check serializes saves and coalesces intervening changes. The desktop takes an exclusive nonblocking profile lock before reading any local state. A second production launch using that data directory exits. The kernel releases the lock on process exit. Never remove a live lock file. This coordinates cooperating instances on local filesystems. Older builds, direct file editors and multiple profiles are outside this protocol. The gallery uses no production storage.

At startup the shell paints before the registry loads. With restoration enabled only the active repository is inspected initially. Explicit launch paths take priority. **Toggle session restoration** controls reopening tabs. Disabled restoration preserves organization. Each activation revalidates on a worker. The desktop retains up to three inactive handles and snapshots with at most 2,000 changed rows each. Larger or older tabs reopen lazily. Cached results are provisional while rechecking. Only the active inspection owns monitoring. Switching cancels pending work and generations reject stale results. Closing releases cached resources. The virtual list renders visible sidebar rows and reuses its filtered IDs until the registry or search changes. See [measurements](benchmarks.md).

## Interaction references

The workflow draws on [GitHub Desktop](https://docs.github.com/en/desktop/adding-and-cloning-repositories/cloning-and-forking-repositories-from-github-desktop), [GitKraken](https://github.com/gitkraken/gitkraken-desktop-docs/blob/main/gitkraken-desktop/interface.md), [Fork](https://git-fork.com/), [Sublime Merge](https://forum.sublimetext.com/t/sublime-merge-remove-items-on-switch-repo-list/39013), [GitButler](https://docs.gitbutler.com/getting-started), [Zed](https://zed.dev/docs/windows-and-projects), [VS Code](https://code.visualstudio.com/docs/editing/getting-started/tips-and-tricks) and [Lazygit](https://github.com/jesseduffield/lazygit). Key decisions were one window with tabs, fast keyboard switching, explicit stale-entry recovery and separating registration from filesystem changes.

## Remotes

F4 or Settings → Repository remotes opens [remote configuration and transfers](remote-operations.md). Select a destination for each operation. Distinct tabs can transfer concurrently subject to the shared writer lease and a three-job desktop cap. Progress belongs to the originating repository. Switching tabs keeps the job alive. Cancel on the original tab. Closing a busy repository is refused until completion. Return to the tab to see refreshed state. Session restoration never initiates a network request.

## Branch state

[Branch organization](branches.md) uses branches-v1 files keyed by the common Git directory. Favorites, recent names and grouping follow shared refs. A remembered previous HEAD is offered only in its original worktree. Drafts remain worktree-local. Changing repositories cancels obsolete branch reviews. Reopening a tab revalidates its refs. A [pending publication](remote-operations.md#persistent-verification) remains relevant across linked tabs and restarts.

## GitHub platform

[Hosted associations](github-integration.md) persist per registry entry and remote name as a pair of account and repository numbers. Older entries default to no pairs. Changing an account preference never rewrites a Git URL. Verify moved destinations again.

## Hosted activity

Saved numeric links expose Local activity without fetching remote data. Removing a repository from the library does not purge [collaboration data](collaboration.md).

## Linked worktrees

The optional family hint on each entry is populated when opened or registered. The family-only sidebar filter and open-after-creation preference default off in old profiles. Register preserves the active tab. Use Git relocation from the manager to move a checkout. Editing a display name or removing a library entry never moves files. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stack identity follows the verified common directory across tabs. Library names and removal from the library never rename or delete a branch or its stack.

## Hosted stacks

Save hosting identity records routing information. The [stack worker](stacked-pull-requests.md) verifies the project again and stores associations separately from library labels.
