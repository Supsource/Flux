# Flux design system

Flux uses neutral, tightly spaced surfaces and a mint or deep teal accent. The folded F mark and line icons share a rounded stroke. Reserve the accent for identity, primary actions and selection. A cool blue outline identifies keyboard focus independently of selection. Keep the native title bar, with commands in a compact toolbar and low-priority state in the bottom strip. Empty workspaces offer only actions that work.

[Dark shell](screenshots/app-dark.png) · [Light shell](screenshots/app-light.png) · [Dark controls](screenshots/gallery-dark.png) · [Light controls](screenshots/gallery-light.png)

## Reference decisions

[Linear’s design update](https://linear.app/changelog/2024-03-20-new-linear-ui) informed the surface hierarchy. [Zed’s command palette](https://zed.dev/docs/command-palette) and [VS Code’s layout](https://code.visualstudio.com/docs/editing/getting-started/userinterface) motivated the keyboard entry point and independently resizable navigation. The [GitHub Desktop shortcut guide](https://docs.github.com/en/desktop/overview/github-desktop-keyboard-shortcuts), [Sublime Merge](https://www.sublimemerge.com/docs/getting_started) and [GitKraken](https://help.gitkraken.com/gitkraken-desktop/tips/) illustrate exposing the same action through different input methods. [Fork](https://git-fork.com/) and [GitButler](https://gitbutler.com/) informed the decision to reserve the flexible center for future repository content.

## Tokens and themes

Use `crates/flux-ui/src/tokens.rs` as the source of truth. Read `*cx.global::<Theme>()` in a view and pass the palette to component functions. Appearance in flux-core is the user choice. System follows the platform appearance reported by GPUI. The two palettes have individually chosen values. To introduce another palette, supply a complete Theme, extend resolution and persistence deliberately and run contrast tests. There is no external theme loader.

| Group | Usage |
| --- | --- |
| Background, panel, surface, secondary, raised | Workspace, navigation, chrome, grouped controls and overlays |
| Border, divider, overlay | Control edges, panel seams and modal scrim |
| Text, subtle, muted, disabled | Body, labels, metadata and unavailable actions |
| Accent, on_accent, hover, active, selected, focus | Actions and interaction states |
| Success, warning, error, info | Pair with a label or a distinct icon |
| Git | Named file states, staged and unstaged, graph lanes, branch, incoming and outgoing, line and inline change fills |

The repository view pairs semantic Git colors with separate Index and Worktree labels. Always include text or a shape for status. Line fills are backgrounds. Do not use them as text colors.

Use `Typography::typeface` with Type roles. GPUI supplies the native interface font. Body and button text use 13 logical pixels, metadata, labels, shortcuts and tips use 12, headings use 15 and empty-state titles use 21. Key and Code use Menlo, Consolas or the generic monospace family by platform with GPUI font substitution. No fonts are bundled.

Use XS, SM, MD, LG and XL for 4, 8, 12, 16 and 24 logical pixel spacing. Controls are 28 high, rows 32 and toolbars 42. The default icon is 16, corners 5, rules 1 and the divider hit target 6. Keep panels flexible. Use a bounded viewport and scroll for growing content.

Icons in `icons.rs` are original MIT-licensed SVG paths, embedded through GPUI AssetSource on a 20-unit grid with 1.6-unit strokes. Pass color explicitly, for example `Icon::Branch.draw(t.git.branch)`. GPUI rasterizes at display scale. Keep icons simple and supply names for icon-only actions.

## Component API

Build elements in render, keep mutable state in the owning view and pass a GPUI listener to each control. Give sibling controls distinct stable IDs. Use a stateful parent with an ID to scope repeated groups.

```rust
button(t, "apply", Variant::Primary, State::Enabled, cx.listener(Self::apply))
    .aria_label("Apply")
    .child("Apply")
```

- **Actions** use button variants Primary, Secondary, Ghost and Destructive. State gates interaction for Disabled and Loading. Pass the reduced-motion flag to Loading. Use action, icon_button, choice, segments and segment to compose toggles, checkboxes, switches and radio groups.
- **Fields** use `cx.new(|cx| Input::new(Field::Search, "Filter icons", cx))`. Keep the entity across renders. Subscribe to Edited, read value and use clear when resetting. Single, Multi and Search share platform text input, UTF-16 conversion, selection and clipboard handling. Use header for a visible field label and message for validation. Multi supports explicit line breaks and caret following. These short fields lack soft wrapping, undo history and full document-editor navigation.
- **Navigation** uses item for sidebar and list rows, tree_item for expandable sections, tabs and tab for tab strips, icon_button for close, and crumb for paths. Compose selection and close callbacks separately.
- **Feedback** uses tooltip, badge, message, progress, spinner, empty and toast. The owner handles dismissal. Keep interactions immediate. Only the loading indicator animates, with a capped frame rate and static fallback.
- **Overlays** use popover, menu, select and dialog. The shell owns anchors, selection and return focus. See gallery.rs for confirmation and dropdown composition. Use an occluding backdrop and an Escape path. Place safe actions first in confirmations.
- **Layout** uses row, column, spacer, divider, toolbar, panel_header, status_bar, scroll and split_handle. The owner clamps the split width. Use GPUI uniform_list for fixed-height large collections and build only the supplied range.

## Interaction and accessibility

Tab and Shift+Tab traverse controls. GPUI turns Enter and Space presses into clicks on release. Right-click or Shift+F10 opens workspace actions. The palette accepts case-insensitive words in any order. Up, Down and Tab move the highlighted result, Enter runs it and Escape closes. Settings uses arrows for theme selection and Tab for the remaining controls. Theme changes apply immediately. Escape dismisses without rolling back choices.

Use GPUI roles, accessible names, selected or toggled states and visible focus indicators. Text contrast tests cover normal semantic foregrounds against the main surfaces. Custom-painted field text does not expose full native document semantics. Assistive technology behavior, composition across input methods and live platform appearance changes require platform testing. No screen-reader conformance claim is made.

## Gallery and contributions

Run `cargo run -p flux --features gallery`. Controls demonstrates interactive states and overlays. Foundations displays typography, spacing, Git colors and icons. Virtual list contains 10,000 generated rows. Switch themes in Controls or Foundations. The gallery stays out of default builds and never writes preferences.

Before adding a component, look for an existing primitive with the same interaction. Place reusable presentation in flux-ui and feature behavior in flux. Add a gallery example and tests for keyboard and failure paths. Run the [development checks](development.md), compare both themes at default and minimum dimensions, then update references when changes are intentional.

## Repository workspace

The shell uses compact dynamic tabs with stable IDs, a virtualized repository navigator and a single active dialog. Keep display names independent of element IDs. Truncate long labels and keep underlying native paths intact. Pair the favorite star and warning icon with the organization or recovery controls. Reuse Input, choice, dialog, tabs, tab, action and spinner. Show real operation stages without guessed percentages. Verify both themes against the [light workspace](screenshots/workspace-restore.png), [dark workspace](screenshots/workspace-tabs.png) and [quick switcher](screenshots/workspace-quick.png).

## Working changes

Use CHANGE_WIDTH, REVIEW_MIN, SPLIT_MIN and GUTTER for navigator and viewer geometry. The navigator and code viewport are independent uniform lists. A single visual row owns both split cells. Their widths depend on the viewport and divider ratio, never on line length. Wrapped continuation rows suppress repeated numbers. Use Type::Code, fixed number gutters and the shared Git line and intraline backgrounds. Added and removed signs, mode labels and index/disk letters convey meaning alongside color. Syntax tones map to theme values at paint time. Selection takes precedence over search, which takes precedence over intraline backgrounds.

The compact file-first workflow draws on [GitHub Desktop](https://docs.github.com/en/desktop/making-changes-in-a-branch/committing-and-reviewing-changes-to-your-project-in-github-desktop) and [Zed](https://zed.dev/docs/git). [GitKraken](https://help.gitkraken.com/gitkraken-desktop/diff/) and [JetBrains](https://www.jetbrains.com/help/idea/differences-viewer.html) informed layout switching and context controls. [Lazygit](https://github.com/jesseduffield/lazygit/blob/master/docs/keybindings/Keybindings_en.md) informed keyboard access across panes. See [native captures](working-changes.md#native-captures) for review states. The custom source viewport provides keyboard and pointer interaction. It has no tested screen-reader text-range interface.

## Repository actions

Use the compact action row above Changes. Reserve its space for the current confirmation, cancellation or outcome. Keep an explicit verb, count or path and separate confirmation even for shortcuts. Pair semantic colors with Index and Disk letters, checkmarks and changed-line markers. Compose with the same single and multiline inputs used elsewhere. Test split, inline and narrow layouts in both themes.

## Branch controls

Use a searchable virtual list for choosing references. Pair identity and text status with the branch glyph. Keep the highlighted row separate from the current marker. Emphasize destructive confirmation only in its review. Branch comparisons use the shared code viewer and an explicit read-only label. Check [native branch captures](branches.md#native-macos-captures) in both themes.

## [Commit history](history.md)

The timeline uses a uniform list, theme graph colors, hollow merge nodes and textual decorations. The compact layout drops author and date columns before sacrificing subject space. Keep the inspector independently scrollable and the footer reachable. Compare [dark](screenshots/history-dark.png), [light](screenshots/history-light.png) and [page boundary](screenshots/history-large.png) captures.

## [Advanced local operations](advanced-operations.md)

The operations view uses History controls, semantic warning text, virtual rows and scrollable inspectors. Confirmation names the effect before the final button. Keep keyboard and palette routes on the same preview path.

## Conflict workflows

Document-mode Input supports multiline selection, tabs and bounded undo. Use semantic Git colors plus source labels, numbered lines and textual warnings. See [resolution](conflict-resolution.md), [editor](merge-editor.md) and [operation limits](interrupted-operations.md).

## Interactive rebase

Use compact positional rows, action labels, move controls and a separate review action. Keep confirmation reachable above long mappings. Use the shared document input for resolution and message text. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

[Line origins](blame.md) use virtualized rows, a distinct attribution gutter and text labels for local edits. Use the shared keyboard focus and confirmation controls for investigation actions.

## GitHub platform

GitHub account dialogs use the shared overlay, focus controls, scroll panel and semantic colors. Show the selected account, textual visibility and stale state. Use distinct review and execution controls for publication. See [native examples](github-integration.md).

## Pull request integration

Hosted review uses shared overlays, buttons, inputs and virtualized line styling. Keep stale anchors and uncertain operations visible in text. Compare [unified](screenshots/pr-inline.png) and [split](screenshots/pr-split.png) projections in both themes.

## Conversation views

Keep repository and account visible during review. Use textual state badges, indented replies and an explicit accepted-answer label. Preview provider text without embedded resources. Compare [dark](screenshots/collab-issue.png), [light](screenshots/collab-talk.png) and [narrow search](screenshots/collab-narrow.png) fixtures.

## Delivery screens

Show repository and account context at all times. Keep textual status alongside semantic color. Use virtualized monospaced log rows and separate hosted confirmation views. Compare [dark runs](screenshots/delivery-runs.png), [light releases](screenshots/delivery-releases.png) and [confirmation](screenshots/delivery-control.png).

## Linked worktrees

The native manager uses the shared dialog, inputs, semantic controls, scroll panels and virtual list. Distinguish keyboard selection from the active checkout badge. Keep administrative actions behind explicit review. Use [native captures](parallel-development.md#native-examples) for light, dark and narrow comparisons. See [worktree lifecycle and limits](worktrees.md).

## [Local stacks](stacked-branches.md)

Stack rows show sequence number, declared parent, commit count, text health and occupancy. Preserve keyboard review, independent comparison modes, explicit write confirmation and both themes.

## Hosted stacks

The [stack panel](stacked-pull-requests.md) pairs a head-to-parent label with PR state and a textual action. Keep expected tips visible on review and expose a single explicit confirmation. Use the fixture banner only in development.
