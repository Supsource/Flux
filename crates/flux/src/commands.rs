use flux_core::{Appearance, Preferences};
use flux_ui::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    #[cfg(not(feature = "gallery"))]
    Resolve(crate::history::Resolve),
    #[cfg(not(feature = "gallery"))]
    Review(crate::review::Action),
    Create,
    CloneRepo,
    Path,
    Switch,
    Next,
    Previous,
    Reopen,
    Favorite,
    Reveal,
    Manage,
    Remove,
    Restore,
    Open,
    Refresh,
    Close,
    Toggle,
    #[cfg(not(feature = "gallery"))]
    History,
    #[cfg(not(feature = "gallery"))]
    Timeline(crate::history::Action),
    #[cfg(not(feature = "gallery"))]
    WorktreeCreate,
    #[cfg(not(feature = "gallery"))]
    WorktreeStep(bool),
    #[cfg(not(feature = "gallery"))]
    Stacks(bool),
    #[cfg(not(feature = "gallery"))]
    Worktrees(bool),
    #[cfg(not(feature = "gallery"))]
    Branch(crate::branches::Action),
    #[cfg(not(feature = "gallery"))]
    Remote(crate::sync::Action),
    #[cfg(not(feature = "gallery"))]
    Accounts,
    Settings,
    Theme(Appearance),
    ResetLayout,
    Quit,
}
pub struct Entry {
    pub command: Command,
    pub name: &'static str,
    pub icon: Icon,
    pub hint: &'static str,
}
pub const MAC: bool = cfg!(target_os = "macos");
pub const PALETTE: &str = if MAC { "⇧⌘P" } else { "Ctrl+Shift+P" };
pub const SETTINGS: &str = if MAC { "⌘," } else { "Ctrl+," };
pub const SIDEBAR: &str = if MAC { "⌘B" } else { "Ctrl+B" };
pub const THEMES: [(Appearance, Icon); 3] = [
    (Appearance::System, Icon::System),
    (Appearance::Light, Icon::Light),
    (Appearance::Dark, Icon::Dark),
];
pub const COMMANDS: &[Entry] = &[
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Next),
        name: "Next conflicted file",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Previous),
        name: "Previous conflicted file",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::NextBlock),
        name: "Next conflict block",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::PreviousBlock),
        name: "Previous conflict block",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::First),
        name: "Accept conflict stage 2",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Second),
        name: "Accept conflict stage 3",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Both),
        name: "Accept both conflict sides",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Focus),
        name: "Focus merge result",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Find),
        name: "Find in merge result",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Save),
        name: "Review saving merge result",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Stage),
        name: "Review staging disk result",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Publish),
        name: "Review saving and staging resolution",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Continue),
        name: "Review operation continuation",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Abort),
        name: "Review safe abort",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Resolve(crate::history::Resolve::Reload),
        name: "Reload conflicts",
        icon: Icon::Warning,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Conflicts),
        name: "Resolve conflicts or review interrupted operation",
        icon: Icon::Warning,
        hint: "Shift F4",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::VerifyRecord),
        name: "Verify recovery point against current state",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::ReloadLog),
        name: "Refresh log entries",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Recover),
        name: "Create recovery branch at selected object",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::InspectStash),
        name: "Inspect tracked stash diff",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::DropStash),
        name: "Review dropping stash",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::PopStash),
        name: "Preview pop stash with index",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::ApplyStash),
        name: "Preview apply stash",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::SaveStash),
        name: "Preview new stash",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Queue),
        name: "Queue or remove selected commit",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Mixed),
        name: "Preview mixed reset",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Soft),
        name: "Preview soft reset",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Revert),
        name: "Preview revert",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Pick),
        name: "Preview cherry-pick",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Reflog),
        name: "Explore local reflog",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Ledger),
        name: "Operation history and recovery",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Stashes),
        name: "Stashes · save, inspect or apply",
        icon: Icon::History,
        hint: "Shift F3",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Investigate),
        name: "Inspect file · blame, rename history and content search",
        icon: Icon::History,
        hint: "I",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Bisect),
        name: "Start or resume bisect",
        icon: Icon::History,
        hint: "G",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Search),
        name: "Search history",
        icon: Icon::History,
        hint: "/",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Jump),
        name: "Jump to commit by ID",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Head),
        name: "Jump to HEAD",
        icon: Icon::History,
        hint: "H",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Graph),
        name: "Focus commit graph",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Details),
        name: "Focus commit details",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Files),
        name: "Focus historical changed files",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Copy),
        name: "Copy selected commit ID",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Pin),
        name: "Pin selected commit as comparison base",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Compare),
        name: "Compare selected commit with HEAD",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Path),
        name: "Open selected file history",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Tag),
        name: "Create local tag at selected commit…",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Branch),
        name: "Create branch at selected commit…",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Parent),
        name: "Navigate to first parent",
        icon: Icon::History,
        hint: "P",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Next),
        name: "Select next commit",
        icon: Icon::History,
        hint: "↓",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Previous),
        name: "Select previous commit",
        icon: Icon::History,
        hint: "↑",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Reload),
        name: "Refresh history",
        icon: Icon::History,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Changes),
        name: "Open working changes",
        icon: Icon::History,
        hint: "F3",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Timeline(crate::history::Action::Open),
        name: "Open history",
        icon: Icon::History,
        hint: "F3",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Favorite),
        name: "Toggle favorite current branch",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Copy),
        name: "Copy current branch name",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Merge),
        name: "Preview branch merge…",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Compare),
        name: "Compare branches…",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Rename),
        name: "Rename current branch…",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Create),
        name: "Create branch…",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::WorktreeCreate,
        name: "Create worktree…",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::WorktreeStep(false),
        name: "Next worktree",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::WorktreeStep(true),
        name: "Previous worktree",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Stacks(false),
        name: "Manage stacks…",
        hint: "F1",
        icon: Icon::Branch,
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Stacks(true),
        name: "Quick stack navigation…",
        hint: "⇧F1",
        icon: Icon::Branch,
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Worktrees(true),
        name: "Switch worktree…",
        icon: Icon::Branch,
        hint: "F11",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Worktrees(false),
        name: "Manage worktrees…",
        icon: Icon::Branch,
        hint: "⇧F11",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Manage),
        name: "Manage branches…",
        icon: Icon::Branch,
        hint: "⇧F2",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Branch(crate::branches::Action::Quick),
        name: "Switch branch…",
        icon: Icon::Branch,
        hint: "F2",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Manage),
        name: "Manage remotes",
        icon: Icon::Settings,
        hint: "F4",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Add),
        name: "Add remote",
        icon: Icon::Repository,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Fetch),
        name: "Fetch current or selected remote",
        icon: Icon::Fetch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::All),
        name: "Fetch all remotes",
        icon: Icon::Fetch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Pull),
        name: "Pull fast-forward only",
        icon: Icon::Pull,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Push),
        name: "Push current branch",
        icon: Icon::Push,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Publish),
        name: "Publish current branch",
        icon: Icon::Push,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Track),
        name: "Configure upstream",
        icon: Icon::Branch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Lease),
        name: "Review force with lease",
        icon: Icon::Push,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Refresh),
        name: "Refresh synchronization state",
        icon: Icon::Fetch,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Remote(crate::sync::Action::Cancel),
        name: "Cancel remote operation",
        icon: Icon::Close,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Accounts,
        name: "Accounts · GitHub, Actions, releases, settings, issues, discussions and pull requests",
        icon: Icon::Account,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Restore)),
        name: "Restore tracked file from index",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Recover)),
        name: "Recover previous working file",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Compose)),
        name: "Focus commit message",
        icon: Icon::Commit,
        hint: "F9",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Submit)),
        name: "Create commit",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Amend)),
        name: "Toggle amend mode",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::Identity,
        )),
        name: "Configure repository identity",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Undo)),
        name: "Undo last eligible Flux commit",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::StageHunk,
        )),
        name: "Stage current hunk",
        icon: Icon::Commit,
        hint: "F5",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::UnstageHunk,
        )),
        name: "Unstage current hunk",
        icon: Icon::Commit,
        hint: "F5",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::StageLines,
        )),
        name: "Stage selected lines",
        icon: Icon::Commit,
        hint: "Shift F5",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::UnstageLines,
        )),
        name: "Unstage selected lines",
        icon: Icon::Commit,
        hint: "Shift F5",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Stage)),
        name: "Stage selected files",
        icon: Icon::Commit,
        hint: "F6",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(crate::review::Write::Unstage)),
        name: "Unstage selected files",
        icon: Icon::Commit,
        hint: "Shift F6",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::StageAll,
        )),
        name: "Stage all eligible files",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mutate(
            crate::review::Write::UnstageAll,
        )),
        name: "Unstage all staged files",
        icon: Icon::Commit,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Files),
        name: "Focus changed files",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Viewer),
        name: "Focus diff viewer",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Next),
        name: "Next changed file",
        icon: Icon::File,
        hint: "F8",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Prev),
        name: "Previous changed file",
        icon: Icon::File,
        hint: "Shift F8",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Forward),
        name: "Next hunk",
        icon: Icon::File,
        hint: "F7",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Back),
        name: "Previous hunk",
        icon: Icon::File,
        hint: "Shift F7",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Mode),
        name: "Toggle side-by-side diff",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Filter),
        name: "Search changed files",
        icon: Icon::File,
        hint: if MAC { "⇧⌘F" } else { "Ctrl+Shift+F" },
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Find),
        name: "Search current diff",
        icon: Icon::File,
        hint: if MAC { "⌘F" } else { "Ctrl+F" },
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Space),
        name: "Show whitespace",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Expand),
        name: "Expand all context",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Collapse),
        name: "Collapse context",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Edit),
        name: "Open in text editor",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Relative),
        name: "Copy relative path",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Absolute),
        name: "Copy absolute path",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Reveal),
        name: "Reveal file in folder",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Copy),
        name: "Copy comparison text",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Hunk),
        name: "Copy current hunk text",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Tree),
        name: "Toggle file tree",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Ignore),
        name: "Ignore whitespace",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Wrap),
        name: "Wrap lines",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Syntax),
        name: "Syntax highlighting",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Inline),
        name: "Intraline highlights",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Font),
        name: "Cycle font size",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Lines),
        name: "Cycle context lines",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Ignored),
        name: "Show ignored files",
        icon: Icon::File,
        hint: "",
    },
    #[cfg(not(feature = "gallery"))]
    Entry {
        command: Command::Review(crate::review::Action::Ref),
        name: "Copy line reference",
        icon: Icon::File,
        hint: "",
    },
    Entry {
        command: Command::Toggle,
        name: "Toggle sidebar",
        icon: Icon::Panel,
        hint: SIDEBAR,
    },
    Entry {
        command: Command::Settings,
        name: "Appearance settings",
        icon: Icon::Settings,
        hint: SETTINGS,
    },
    Entry {
        command: Command::Theme(Appearance::System),
        name: "Use system appearance",
        icon: Icon::System,
        hint: "",
    },
    Entry {
        command: Command::Theme(Appearance::Light),
        name: "Use light appearance",
        icon: Icon::Light,
        hint: "",
    },
    Entry {
        command: Command::Theme(Appearance::Dark),
        name: "Use dark appearance",
        icon: Icon::Dark,
        hint: "",
    },
    Entry {
        command: Command::ResetLayout,
        name: "Restore default layout",
        icon: Icon::History,
        hint: "",
    },
    Entry {
        command: Command::Quit,
        name: "Quit Flux",
        icon: Icon::Close,
        hint: if MAC { "⌘Q" } else { "Ctrl+Q" },
    },
    Entry {
        command: Command::Open,
        name: "Open repository",
        icon: Icon::Folder,
        hint: if MAC { "⌘O" } else { "Ctrl+O" },
    },
    Entry {
        command: Command::Refresh,
        name: "Refresh repository",
        icon: Icon::Fetch,
        hint: if MAC { "⌘R" } else { "Ctrl+R" },
    },
    Entry {
        command: Command::Close,
        name: "Close repository",
        icon: Icon::Close,
        hint: if MAC { "⇧⌘W" } else { "Ctrl+Shift+W" },
    },
    Entry {
        command: Command::Create,
        name: "Create repository",
        icon: Icon::Repository,
        hint: if MAC { "⌘N" } else { "Ctrl+N" },
    },
    Entry {
        command: Command::CloneRepo,
        name: "Clone repository",
        icon: Icon::Pull,
        hint: if MAC { "⇧⌘C" } else { "Ctrl+Shift+C" },
    },
    Entry {
        command: Command::Path,
        name: "Open by path",
        icon: Icon::Folder,
        hint: "",
    },
    Entry {
        command: Command::Switch,
        name: "Switch repository",
        icon: Icon::Search,
        hint: if MAC { "⌘P" } else { "Ctrl+P" },
    },
    Entry {
        command: Command::Next,
        name: "Next tab",
        icon: Icon::Right,
        hint: if MAC { "⌃TAB" } else { "Ctrl+Tab" },
    },
    Entry {
        command: Command::Previous,
        name: "Previous tab",
        icon: Icon::Left,
        hint: if MAC { "⌃⇧TAB" } else { "Ctrl+Shift+Tab" },
    },
    Entry {
        command: Command::Reopen,
        name: "Reopen closed tab",
        icon: Icon::History,
        hint: if MAC { "⇧⌘T" } else { "Ctrl+Shift+T" },
    },
    Entry {
        command: Command::Favorite,
        name: "Toggle favorite",
        icon: Icon::Check,
        hint: "",
    },
    Entry {
        command: Command::Reveal,
        name: "Reveal in file manager",
        icon: Icon::Folder,
        hint: "",
    },
    Entry {
        command: Command::Manage,
        name: "Organize repository",
        icon: Icon::Settings,
        hint: "",
    },
    Entry {
        command: Command::Remove,
        name: "Remove from Flux",
        icon: Icon::Close,
        hint: "",
    },
    Entry {
        command: Command::Restore,
        name: "Toggle session restoration",
        icon: Icon::History,
        hint: "",
    },
];
pub fn search(q: &str, active: bool) -> impl Iterator<Item = &'static Entry> + '_ {
    COMMANDS.iter().filter(move |e| {
        match e.command {
            Command::Open
            | Command::Create
            | Command::CloneRepo
            | Command::Path
            | Command::Switch
            | Command::Next
            | Command::Previous
            | Command::Reopen
            | Command::Favorite
            | Command::Reveal
            | Command::Manage
            | Command::Remove
            | Command::Restore
                if cfg!(feature = "gallery") =>
            {
                return false;
            }
            Command::Favorite
            | Command::Manage
            | Command::Reveal
            | Command::Remove
            | Command::Next
            | Command::Previous
            | Command::Refresh
            | Command::Close
                if !active =>
            {
                return false;
            }
            _ => (),
        }
        q.split_whitespace().all(|term| {
            e.name
                .as_bytes()
                .windows(term.len())
                .any(|part| part.eq_ignore_ascii_case(term.as_bytes()))
        })
    })
}
impl Command {
    pub fn apply(self, p: &mut Preferences) {
        match self {
            Self::Toggle => p.sidebar_hidden ^= true,
            Self::Theme(a) => p.appearance = a,
            Self::ResetLayout => {
                *p = Preferences {
                    appearance: p.appearance,
                    ..Default::default()
                }
            }
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration() {
        for (i, e) in COMMANDS.iter().enumerate() {
            assert!(
                !COMMANDS[..i]
                    .iter()
                    .any(|other| other.command == e.command || other.name == e.name)
            );
        }
        assert_eq!(
            search(" DARK app ", false).next().map(|e| e.command),
            Some(Command::Theme(Appearance::Dark))
        );
        assert_eq!(
            search("clone", false).count(),
            usize::from(!cfg!(feature = "gallery"))
        );
    }
    #[test]
    fn reset_preserves_theme() {
        let mut p = Preferences::default();
        Command::Toggle.apply(&mut p);
        assert!(p.sidebar_hidden);
        Command::Theme(Appearance::Light).apply(&mut p);
        p.sidebar_width = 300;
        Command::ResetLayout.apply(&mut p);
        assert_eq!(
            p,
            Preferences {
                appearance: Appearance::Light,
                ..Default::default()
            }
        );
    }
}
