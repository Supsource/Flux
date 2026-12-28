pub const CHANGE_WIDTH: f32 = 212.;
pub const REVIEW_MIN: f32 = 330.;
pub const SPLIT_MIN: f32 = 500.;
pub const GUTTER: f32 = 48.;
use gpui::{FontWeight, Hsla, Pixels, Styled, px, rgb, rgba};

pub const HAIR: Pixels = px(1.);
pub const XS: Pixels = px(4.);
pub const SM: Pixels = px(8.);
pub const MD: Pixels = px(12.);
pub const LG: Pixels = px(16.);
pub const XL: Pixels = px(24.);
pub const CONTROL: Pixels = px(28.);
pub const ROW: Pixels = px(32.);
pub const BAR: Pixels = px(42.);
pub const ICON: Pixels = px(16.);
pub const HANDLE: Pixels = px(6.);
pub const RADIUS: Pixels = px(5.);
pub const DIALOG: Pixels = px(448.);
pub const FOCUS: Pixels = HAIR;
pub const LINE: Pixels = px(20.);
pub const BODY: Pixels = px(13.);
pub const MONO: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "monospace"
};
#[derive(Clone, Copy)]
pub enum Type {
    Body,
    Title,
    Heading,
    Label,
    Button,
    Meta,
    Key,
    Tip,
    Code,
}
pub trait Typography: Styled + Sized {
    fn typeface(self, kind: Type) -> Self {
        use Type::*;
        let size = match kind {
            Title => px(21.),
            Heading => px(15.),
            Meta | Tip | Label | Key => px(12.),
            _ => BODY,
        };
        let weight = match kind {
            Title | Heading | Label => FontWeight::SEMIBOLD,
            Button => FontWeight::MEDIUM,
            _ => FontWeight::NORMAL,
        };
        let this = self
            .text_size(size)
            .line_height(size + px(6.))
            .font_weight(weight);
        if matches!(kind, Code | Key) {
            this.font_family(MONO)
        } else {
            this
        }
    }
}
impl<T: Styled> Typography for T {}

#[derive(Clone, Copy)]
pub struct Git {
    pub added: Hsla,
    pub modified: Hsla,
    pub deleted: Hsla,
    pub renamed: Hsla,
    pub copied: Hsla,
    pub untracked: Hsla,
    pub ignored: Hsla,
    pub conflicted: Hsla,
    pub staged: Hsla,
    pub unstaged: Hsla,
    pub branch: Hsla,
    pub graph: [Hsla; 6],
    pub incoming: Hsla,
    pub outgoing: Hsla,
    pub added_line: Hsla,
    pub removed_line: Hsla,
    pub inserted: Hsla,
    pub removed: Hsla,
}
#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub background: Hsla,
    pub surface: Hsla,
    pub secondary: Hsla,
    pub raised: Hsla,
    pub panel: Hsla,
    pub border: Hsla,
    pub divider: Hsla,
    pub text: Hsla,
    pub subtle: Hsla,
    pub muted: Hsla,
    pub disabled: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub selected: Hsla,
    pub focus: Hsla,
    pub disabled_bg: Hsla,
    pub overlay: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub info: Hsla,
    pub git: Git,
}
impl Theme {
    pub fn new(dark: bool) -> Self {
        let c = |night, day| Hsla::from(rgb(if dark { night } else { day }));
        let success = c(0x68d6a1, 0x137447);
        let warning = c(0xf4bf73, 0x925100);
        let error = c(0xff8791, 0xbc2940);
        let info = c(0x83baff, 0x215fb0);
        let violet = c(0xb7a2ff, 0x6945b9);
        let accent = c(0x62dfc6, 0x006c5d);
        let muted = c(0x98a3b2, 0x596577);
        Self {
            dark,
            background: c(0x14171c, 0xffffff),
            surface: c(0x1a1e25, 0xfafbfd),
            secondary: c(0x242932, 0xeff2f6),
            raised: c(0x20252d, 0xffffff),
            panel: c(0x181c22, 0xf4f6f9),
            border: c(0x424b58, 0xc7ced8),
            divider: c(0x2b313b, 0xdfe4eb),
            text: c(0xf1f4f8, 0x18212e),
            subtle: c(0xbec7d4, 0x3d495c),
            muted,
            disabled: c(0x778292, 0x788496),
            accent,
            on_accent: c(0x0e2121, 0xffffff),
            hover: c(0x303743, 0xe6ebf1),
            active: c(0x394552, 0xd8dfe8),
            selected: c(0x193f3c, 0xd8f3eb),
            focus: c(0x72cfff, 0x1664cb),
            disabled_bg: c(0x272d36, 0xeef1f5),
            overlay: rgba(if dark { 0x04070c88 } else { 0x17233444 }).into(),
            success,
            warning,
            error,
            info,
            git: Git {
                added: success,
                modified: warning,
                deleted: error,
                renamed: violet,
                copied: info,
                untracked: accent,
                ignored: muted,
                conflicted: c(0xff9d71, 0xa73a0f),
                staged: success,
                unstaged: warning,
                branch: violet,
                graph: [accent, info, violet, warning, error, success],
                incoming: info,
                outgoing: violet,
                added_line: c(0x16392b, 0xe3f8e9),
                removed_line: c(0x43212c, 0xffeaee),
                inserted: c(0x22563d, 0xb8ebcd),
                removed: c(0x692f40, 0xffc6ce),
            },
        }
    }
}
pub const QUICK: Pixels = px(268.);
pub const MIN_CONTENT: Pixels = px(300.);
pub const MARK: Pixels = px(60.);
pub const MENU: Pixels = px(232.);
pub const SWATCH: Pixels = px(100.);

#[cfg(test)]
mod tests {
    use super::Theme;
    use gpui::Hsla;

    fn luminance(color: Hsla) -> f32 {
        let c = color.to_rgb();
        let linear = |x: f32| {
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    #[test]
    fn normal_text_contrast() {
        for dark in [false, true] {
            let t = Theme::new(dark);
            for bg in [t.panel, t.background, t.raised, t.surface] {
                for fg in [
                    t.text, t.subtle, t.muted, t.accent, t.error, t.success, t.warning, t.info,
                ] {
                    let (a, b) = (luminance(bg), luminance(fg));
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{fg:?} on {bg:?}"
                    );
                }
            }
        }
    }
}
