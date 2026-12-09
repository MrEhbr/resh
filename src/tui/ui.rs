//! Lays out and draws the picker: prompt, source tabs, session list, preview pane and key hints.

use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Tabs},
};
use strum::VariantArray;
use unicode_width::UnicodeWidthStr;

use super::{preview::PreviewPane, state::State, theme};
use crate::session::{Discard, Scope};

/// Narrowest terminal that shows the preview beside the list rather than below it.
const SIDE_BY_SIDE: u16 = 100;

/// Rows the prompt, tabs and list keep at least when the preview is below them.
const MIN_STACKED_SIDE: u16 = 5;

/// Draws `state`: the prompt with the query scrolled to keep the cursor visible and the match
/// counter, the source tabs, the list, the selected session's preview beside the list when the
/// terminal is at least [`SIDE_BY_SIDE`] wide, else below it, and the failure or else the key hints,
/// `^d` named after what it does to the selected session.
pub(super) fn render(state: &mut State, frame: &mut Frame) {
    let [body, footer_area] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
    let (side, divider, preview_area) = if body.width >= SIDE_BY_SIDE {
        let [side, divider, preview] =
            Layout::horizontal([Constraint::Percentage(45), Constraint::Length(1), Constraint::Fill(1)]).areas(body);
        (side, Some(divider), preview)
    } else {
        let side = (body.height * 2 / 5).max(MIN_STACKED_SIDE);
        let [side, preview] = Layout::vertical([Constraint::Length(side), Constraint::Fill(1)]).areas(body);
        (side, None, preview)
    };
    let [prompt_row, tabs_area, list_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1)]).areas(side);

    let prompt = Span::styled("> ", theme::ACCENT);
    let counter = format!("{}/{}", state.list.visible.len(), state.list.sessions.entries().len());
    let [prompt_area, query_area, counter_area] = Layout::horizontal([
        Constraint::Length(prompt.width() as u16),
        Constraint::Fill(1),
        Constraint::Length(counter.width() as u16 + 1),
    ])
    .areas(prompt_row);
    frame.render_widget(prompt, prompt_area);
    frame.render_widget(Line::styled(counter, theme::MUTED).right_aligned(), counter_area);
    let query = &state.query;
    let scroll = query.visual_scroll(usize::from(query_area.width).saturating_sub(1));
    if query.value().is_empty() {
        frame.render_widget(Span::styled("search sessions…", theme::MUTED), query_area);
    } else {
        frame.render_widget(Paragraph::new(query.value()).scroll((0, scroll as u16)), query_area);
    }
    frame.set_cursor_position((query_area.x + (query.visual_cursor() - scroll) as u16, query_area.y));

    let tabs = Tabs::new(Scope::VARIANTS.iter().map(ToString::to_string))
        .select(state.scope as usize)
        .style(theme::MUTED)
        .highlight_style(theme::ACTIVE_TAB)
        .divider(" · ")
        .padding("", "");
    frame.render_widget(tabs, tabs_area);

    frame.render_widget(&mut state.list, list_area);
    if let Some(divider) = divider {
        frame.render_widget(Block::new().borders(Borders::LEFT).border_style(theme::MUTED), divider);
    }
    frame.render_widget(PreviewPane::new(state.list.selected(), &mut state.previews), preview_area);

    let footer: Line = match &state.status {
        Some(status) => Line::styled(status.as_str(), theme::ERROR),
        None => {
            let discard = match state.discard() {
                Some(Discard::Kill(_)) => Some(("^d", "kill")),
                Some(Discard::Forget(_)) => Some(("^d", "remove")),
                None => None,
            };
            [("enter", "open")]
                .into_iter()
                .chain(discard)
                .chain([("tab", "source"), ("esc", "quit")])
                .flat_map(|(key, action)| {
                    [Span::styled(key, theme::KEY), Span::styled(format!(" {action}  "), theme::MUTED)]
                })
                .collect()
        },
    };
    frame.render_widget(footer, footer_area);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ratatui::{Terminal, backend::TestBackend, crossterm::event::KeyCode};
    use rstest::rstest;

    use super::*;
    use crate::tui::fixtures::{key, press, previewing, runner, state, state_of, text, type_text};

    /// `state` drawn on a `width` × `height` terminal, as trimmed text rows.
    fn draw(state: &mut State, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(state, frame)).unwrap();
        text(terminal.backend().buffer())
    }

    fn contains(rows: &[String], text: &str) -> bool {
        rows.iter().any(|row| row.contains(text))
    }

    #[test]
    fn picker_shows_the_query_counter_and_tabs() {
        let mut state = state();
        type_text(&mut state, "rag");

        let rows = draw(&mut state, 120, 8);

        assert!(rows[0].starts_with("> rag"), "{rows:#?}");
        assert!(rows[0].contains("1/3"), "{rows:#?}");
        assert!(rows[1].starts_with("all · running · config · zoxide"), "{rows:#?}");
    }

    #[rstest]
    #[case::running(0, "enter open  ^d kill  tab source  esc quit")]
    #[case::configured(1, "enter open  tab source  esc quit")]
    #[case::zoxide(2, "enter open  ^d remove  tab source  esc quit")]
    fn the_ctrl_d_hint_names_what_it_does_to_the_selected_row(#[case] down: usize, #[case] hints: &str) {
        let mut state = state();
        press(&mut state, KeyCode::Down, down);

        let rows = draw(&mut state, 120, 8);

        assert!(rows[7].starts_with(hints), "{rows:#?}");
    }

    #[rstest]
    #[case::wide_sits_beside_the_list(120, "│ 63 28")]
    #[case::narrow_stacks_below_the_list(80, " 78 17")]
    fn the_preview_runs_at_the_pane_size(#[case] width: u16, #[case] expected: &str) {
        let mut state = State::new(previewing("/tmp", "echo $COLUMNS $LINES"), Scope::All, runner());

        let rows = draw(&mut state, width, 30);

        assert!(contains(&rows, expected), "{rows:#?}");
    }

    #[test]
    fn moving_up_from_the_last_row_keeps_the_list_scrolled() {
        let dirs = (0..9).map(|i| PathBuf::from(format!("/d/{i}"))).collect();
        let mut state = state_of(vec![], None, dirs);
        press(&mut state, KeyCode::Down, 8);
        draw(&mut state, 80, 14);

        state.handle(key(KeyCode::Up));

        let rows = draw(&mut state, 80, 14);
        assert!(contains(&rows, "\u{f07b} d/8"), "{rows:#?}");
    }

    #[test]
    fn failure_replaces_the_hints() {
        let mut state = state_of(vec![], None, vec![]);

        state.status = Some("remote control is off".into());

        assert_eq!(draw(&mut state, 80, 8)[7], "remote control is off");
    }
}
