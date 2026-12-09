//! Styles in the terminal's own ANSI palette, the highlight symbol, and the row icons. File-type
//! icons in the folder preview take their truecolor colors from devicons instead.

use ratatui::style::{Color, Modifier, Style};

use crate::rex::ProgramState;

pub(super) const HIGHLIGHT_SYMBOL: &str = "▌ ";

pub(super) const ACCENT: Style = Style::new().fg(Color::Blue);
pub(super) const MUTED: Style = Style::new().fg(Color::DarkGray);
pub(super) const ERROR: Style = Style::new().fg(Color::Red);
pub(super) const SUCCESS: Style = Style::new().fg(Color::Green);
pub(super) const WARNING: Style = Style::new().fg(Color::Yellow);
pub(super) const BRANCH: Style = Style::new().fg(Color::Magenta);
pub(super) const HOST: Style = Style::new().fg(Color::Magenta);
pub(super) const KEY: Style = Style::new().add_modifier(Modifier::BOLD);
pub(super) const SELECTED: Style = Style::new().add_modifier(Modifier::BOLD);
pub(super) const ACTIVE_TAB: Style = ACCENT.add_modifier(Modifier::BOLD.union(Modifier::UNDERLINED));
pub(super) const SEARCH_MATCH: Style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);

/// Row icons (Nerd Font glyphs): a running session, by its programs' state when they report one,
/// a configured one, and any other.
pub(super) const RUNNING_ICON: &str = "\u{f489}";
pub(super) const BLOCKED_ICON: &str = "\u{f009e}";
pub(super) const ERROR_ICON: &str = "\u{f0159}";
pub(super) const DONE_ICON: &str = "\u{f05e0}";
pub(super) const WORKING_ICON: &str = "\u{f0996}";
pub(super) const CONFIG_ICON: &str = "\u{f013}";
pub(super) const OTHER_ICON: &str = "\u{f07b}";

/// The icon and color of a running session whose programs last reported `state`.
pub(super) fn running(state: Option<ProgramState>) -> (&'static str, Style) {
    match state {
        Some(ProgramState::Blocked) => (BLOCKED_ICON, WARNING),
        Some(ProgramState::Error) => (ERROR_ICON, ERROR),
        Some(ProgramState::Done) => (DONE_ICON, SUCCESS),
        Some(ProgramState::Working) => (WORKING_ICON, ACCENT),
        Some(ProgramState::Idle) | None => (RUNNING_ICON, SUCCESS),
    }
}
