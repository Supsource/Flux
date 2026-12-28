use flux_core::{Appearance, Preferences};
use flux_ui::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Toggle,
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
];
pub fn search(q: &str) -> impl Iterator<Item = &'static Entry> + '_ {
    COMMANDS.iter().filter(move |e| {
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
            Self::Settings | Self::Quit => (),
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
            search(" DARK app ").next().map(|e| e.command),
            Some(Command::Theme(Appearance::Dark))
        );
        assert_eq!(search("clone").count(), 0);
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
