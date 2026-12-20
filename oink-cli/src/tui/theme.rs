//! Semantic styles. Colors come from the terminal's 16-color palette, never
//! from fixed RGB values, so the player follows the user's theme. The palette
//! is a fixed player default; `NO_COLOR` drops the colors.

use oink_ui::reader::{NoticeKind, NoticeSubject, ReaderNotice};
use ratatui::style::{Color, Modifier, Style};

/// The symbols in front of checks, fighters, and notices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Marks {
    /// Unicode symbols the system fonts carry, the same set the Kobo draws:
    /// a die for a check, crossed swords for a fighter, and one symbol for
    /// each thing a notice is about.
    #[default]
    Unicode,
    /// The same marks as Nerd Font icons.
    Nerd,
}

impl Marks {
    /// Nerd Font icons in a terminal that ships them built in, whatever font
    /// the reader picked, and Unicode symbols everywhere else. A terminal never
    /// says which font it draws with, so `OINK_NERD_FONT` (`1` or `0`) is the
    /// way to choose in any other terminal.
    pub fn detect(env: impl Fn(&str) -> Option<String>) -> Self {
        if let Some(choice) = env("OINK_NERD_FONT") {
            return if matches!(choice.as_str(), "" | "0") {
                Self::Unicode
            } else {
                Self::Nerd
            };
        }
        // These four draw the Nerd Fonts v3 icons from a font they ship:
        // Ghostty and Rex (Ghostty's renderer) bundle SymbolsNerdFont, WezTerm
        // keeps it as its last fallback, and kitty has had it since 0.36.
        // iTerm2, Terminal.app, Windows Terminal, Alacritty, Zed, and Rio
        // (whose copy is off by default) need a Nerd Font the reader installs.
        let program = env("TERM_PROGRAM").unwrap_or_default().to_lowercase();
        let term = env("TERM").unwrap_or_default();
        let bundles_icons = matches!(program.as_str(), "ghostty" | "wezterm" | "rex")
            || matches!(term.as_str(), "xterm-ghostty" | "xterm-kitty")
            || env("KITTY_WINDOW_ID").is_some();
        if bundles_icons {
            Self::Nerd
        } else {
            Self::Unicode
        }
    }

    pub fn check(self) -> &'static str {
        match self {
            Self::Unicode => "⚄ ",
            Self::Nerd => "\u{f01ce} ",
        }
    }

    pub fn fighter(self) -> &'static str {
        match self {
            Self::Unicode => "⚔ ",
            Self::Nerd => "\u{f0787} ",
        }
    }

    pub fn notice(self, notice: &ReaderNotice) -> &'static str {
        let (unicode, nerd) = match (notice.subject, notice.kind) {
            (NoticeSubject::Item, _) => ("▣ ", "\u{f0726} "),
            (NoticeSubject::Perk, _) => ("★ ", "\u{f04ce} "),
            (NoticeSubject::Ability, _) => ("✦ ", "\u{f0674} "),
            (NoticeSubject::Condition, _) => ("◐ ", "\u{f05f6} "),
            (NoticeSubject::Resource, NoticeKind::Loss) => ("▼ ", "\u{f072e} "),
            (NoticeSubject::Resource, _) => ("▲ ", "\u{f0737} "),
            (NoticeSubject::Rules, _) => ("⚙ ", "\u{f0493} "),
        };
        match self {
            Self::Unicode => unicode,
            Self::Nerd => nerd,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub title: Style,
    pub rule: Style,
    pub prose: Style,
    pub choice_number: Style,
    pub choice: Style,
    /// Patched over every span of the highlighted choice.
    pub choice_selected: Style,
    pub check: Style,
    pub success: Style,
    pub critical_success: Style,
    pub failure: Style,
    pub critical_failure: Style,
    pub gain: Style,
    pub loss: Style,
    pub condition: Style,
    pub note: Style,
    pub the_end: Style,
    pub status: Style,
    pub hint: Style,
    pub resource_full: Style,
    pub resource_half: Style,
    pub resource_low: Style,
    pub marks: Marks,
}

impl Theme {
    /// The fixed terminal palette. `NO_COLOR` drops the colors and keeps
    /// bold, italic, dim, and reverse video.
    pub fn new() -> Self {
        if no_color() {
            Self::monochrome()
        } else {
            Self::colored()
        }
    }

    pub fn colored() -> Self {
        let plain = Style::new();
        Self {
            title: plain.add_modifier(Modifier::BOLD),
            rule: plain.add_modifier(Modifier::DIM),
            prose: plain,
            choice_number: plain.fg(Color::Cyan).add_modifier(Modifier::BOLD),
            choice: plain,
            choice_selected: plain.add_modifier(Modifier::REVERSED),
            check: plain.add_modifier(Modifier::DIM),
            success: plain.fg(Color::Green),
            critical_success: plain.fg(Color::Green).add_modifier(Modifier::BOLD),
            failure: plain.fg(Color::Red),
            critical_failure: plain.fg(Color::Red).add_modifier(Modifier::BOLD),
            gain: plain.fg(Color::Green),
            loss: plain.fg(Color::Red),
            condition: plain.fg(Color::Yellow),
            note: plain.fg(Color::Blue),
            the_end: plain.fg(Color::Magenta).add_modifier(Modifier::BOLD),
            status: plain,
            hint: plain.add_modifier(Modifier::DIM),
            resource_full: plain.fg(Color::Green),
            resource_half: plain.fg(Color::Yellow),
            resource_low: plain.fg(Color::Red).add_modifier(Modifier::BOLD),
            marks: Marks::Unicode,
        }
    }

    /// Bold, italic, dim, and reverse video only.
    pub fn monochrome() -> Self {
        let plain = Style::new();
        Self {
            title: plain.add_modifier(Modifier::BOLD),
            rule: plain.add_modifier(Modifier::DIM),
            prose: plain,
            choice_number: plain.add_modifier(Modifier::BOLD),
            choice: plain,
            choice_selected: plain.add_modifier(Modifier::REVERSED),
            check: plain.add_modifier(Modifier::DIM),
            success: plain,
            critical_success: plain.add_modifier(Modifier::BOLD),
            failure: plain.add_modifier(Modifier::ITALIC),
            critical_failure: plain.add_modifier(Modifier::BOLD | Modifier::ITALIC),
            gain: plain,
            loss: plain,
            condition: plain.add_modifier(Modifier::ITALIC),
            note: plain.add_modifier(Modifier::DIM),
            the_end: plain.add_modifier(Modifier::BOLD),
            status: plain,
            hint: plain.add_modifier(Modifier::DIM),
            resource_full: plain,
            resource_half: plain,
            resource_low: plain.add_modifier(Modifier::BOLD),
            marks: Marks::Unicode,
        }
    }

    /// The style for a resource at `value` out of `max`.
    pub fn resource(&self, value: i32, max: Option<i32>) -> Style {
        let Some(max) = max.filter(|max| *max > 0) else {
            return self.status;
        };
        let ratio = f64::from(value) / f64::from(max);
        if ratio > 0.5 {
            self.resource_full
        } else if ratio > 0.25 {
            self.resource_half
        } else {
            self.resource_low
        }
    }
}

fn no_color() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect(pairs: &[(&str, &str)]) -> Marks {
        Marks::detect(|name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn nerd_icons_come_with_terminals_that_ship_them() {
        assert_eq!(detect(&[("TERM_PROGRAM", "ghostty")]), Marks::Nerd);
        assert_eq!(detect(&[("TERM_PROGRAM", "WezTerm")]), Marks::Nerd);
        assert_eq!(detect(&[("TERM_PROGRAM", "rex")]), Marks::Nerd);
        assert_eq!(detect(&[("TERM", "xterm-kitty")]), Marks::Nerd);
        assert_eq!(
            detect(&[("TERM_PROGRAM", "Apple_Terminal")]),
            Marks::Unicode
        );
        assert_eq!(detect(&[]), Marks::Unicode);
    }

    #[test]
    fn oink_nerd_font_overrides_the_terminal() {
        assert_eq!(
            detect(&[("TERM_PROGRAM", "Apple_Terminal"), ("OINK_NERD_FONT", "1")]),
            Marks::Nerd
        );
        assert_eq!(
            detect(&[("TERM_PROGRAM", "ghostty"), ("OINK_NERD_FONT", "0")]),
            Marks::Unicode
        );
    }

    #[test]
    fn resource_style_follows_the_ratio() {
        let theme = Theme::colored();
        assert_eq!(theme.resource(10, Some(10)), theme.resource_full);
        assert_eq!(theme.resource(6, Some(10)), theme.resource_full);
        assert_eq!(theme.resource(5, Some(10)), theme.resource_half);
        assert_eq!(theme.resource(3, Some(10)), theme.resource_half);
        assert_eq!(theme.resource(2, Some(10)), theme.resource_low);
        assert_eq!(theme.resource(0, Some(10)), theme.resource_low);
        assert_eq!(theme.resource(3, None), theme.status);
        assert_eq!(theme.resource(3, Some(0)), theme.status);
    }

    #[test]
    fn the_fixed_palette_keeps_the_semantic_colors() {
        let theme = Theme::colored();
        assert_eq!(theme.choice_number.fg, Some(Color::Cyan));
        assert_eq!(theme.success.fg, Some(Color::Green));
        assert_eq!(theme.failure.fg, Some(Color::Red));
        assert_eq!(theme.prose.fg, None, "prose follows the terminal theme");
    }

    #[test]
    fn monochrome_drops_the_colors_and_keeps_the_modifiers() {
        let theme = Theme::monochrome();
        assert_eq!(theme.success.fg, None);
        assert_eq!(theme.failure.fg, None);
        assert!(theme.failure.add_modifier.contains(Modifier::ITALIC));
        assert!(theme.title.add_modifier.contains(Modifier::BOLD));
    }
}
