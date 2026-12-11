//! The session list: the sessions a scope and query match, with the highlighted row, drawn as rows.

use frizbee::{MatchIndices, Matcher};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
    widgets::{ListState, StatefulWidget, Widget},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_truncate::UnicodeTruncateStr;
use unicode_width::UnicodeWidthStr;

use super::theme;
use crate::{
    ext::PathExt,
    session::{Scope, Session, SessionKey, Sessions, Source},
};

/// Columns before a row's name: the highlight symbol and the icon.
const ROW_PREFIX: usize = 4;

/// Columns between the name and location columns.
const GAP: usize = 2;

/// Follows the name of the session resh runs in.
const CURRENT_TAG: &str = " current";

/// All the sessions, the ones shown, and the highlighted row; drawn as rows, or why there are none.
/// A row shows an icon (the state when running, else the source), the name with the chars the
/// query matched marked and its `@host` colored, a dimmed `current` on the session resh runs in,
/// and the dimmed location: the directory with `~` for home, as `host:dir` on a host, cut from the
/// start when too long. Names take at most 3/5 of the list.
#[derive(Debug)]
pub(super) struct List {
    pub(super) sessions: Sessions,
    /// The entries shown, in row order: each one's position in `sessions` and the byte offsets of
    /// the chars the query matched in its name.
    pub(super) visible: Vec<MatchIndices>,
    /// The highlighted row and the first row shown.
    pub(super) state: ListState,
}

impl List {
    /// `sessions` with none shown until [`List::filter`].
    pub(super) fn new(sessions: Sessions) -> Self {
        Self { sessions, visible: Vec::new(), state: ListState::default() }
    }

    pub(super) fn selected(&self) -> Option<&Session> {
        Some(&self.sessions.entries()[self.visible.get(self.state.selected()?)?.index as usize])
    }

    /// Moves the highlight `step` rows, wrapping around the ends.
    pub(super) fn move_by(&mut self, step: isize) {
        if !self.visible.is_empty() {
            let row = self.state.selected().unwrap_or(0) as isize + step;
            self.state.select(Some(row.rem_euclid(self.visible.len() as isize) as usize));
        }
    }

    pub(super) fn first(&mut self) {
        self.state.select(self.visible.first().map(|_| 0));
    }

    pub(super) fn last(&mut self) {
        self.state.select(self.visible.len().checked_sub(1));
    }

    /// Shows the entries in `scope` whose names match `query`, best match first; the highlight
    /// keeps its row number, or moves to the last row.
    pub(super) fn filter(&mut self, scope: Scope, query: &str) {
        let entries = self.sessions.entries();
        let names: Vec<&str> = entries.iter().map(Session::name).collect();
        self.visible = Matcher::from_query(query, &frizbee::Config::default())
            .match_list_indices(&names)
            .into_iter()
            .filter(|m| scope.accepts(&entries[m.index as usize]))
            .collect();
        let last = self.visible.len().checked_sub(1);
        self.state.select(last.map(|last| self.state.selected().unwrap_or(0).min(last)));
    }

    /// Highlights the row of `key`, when it is shown.
    pub(super) fn select(&mut self, key: &SessionKey) {
        let entries = self.sessions.entries();
        if let Some(row) = self.visible.iter().position(|m| entries[m.index as usize].key() == *key) {
            self.state.select(Some(row));
        }
    }
}

impl Widget for &mut List {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if self.visible.is_empty() {
            let empty = if self.sessions.entries().is_empty() { "  no sessions" } else { "  no matches" };
            return Line::styled(empty, theme::MUTED).render(area, buf);
        }
        let entries = self.sessions.entries();
        let rows = || self.visible.iter().map(|m| (&entries[m.index as usize], &m.indices));
        let width = usize::from(area.width);
        let tag = |session: &Session| if session.is_current() { CURRENT_TAG } else { "" };
        let titled = |session: &Session| session.name().width() + tag(session).width();
        let name_width = rows().map(|(session, _)| titled(session)).max().unwrap_or(0).min(width * 3 / 5);
        let location_width = width.saturating_sub(ROW_PREFIX + name_width + GAP);
        let lines = rows().map(|(session, matched)| {
            let (icon, style) = match (session.running(), session.source()) {
                (Some(running), _) => theme::running(running.state()),
                (None, Source::Config) => (theme::CONFIG_ICON, theme::ACCENT),
                (None, _) => (theme::OTHER_ICON, theme::MUTED),
            };
            let name = session.name();
            let host_start = session.host().map_or(name.len(), |host| name.len() - host.as_str().len() - 1);
            let mut spans = vec![Span::styled(format!("{icon} "), style)];
            spans.extend(name.grapheme_indices(true).map(|(i, grapheme)| match i {
                _ if matched.contains(&(i as u32)) => Span::styled(grapheme, theme::SEARCH_MATCH),
                _ if i >= host_start => Span::styled(grapheme, theme::HOST),
                _ => Span::raw(grapheme),
            }));
            spans.push(Span::styled(tag(session), theme::MUTED));
            let location = match session.host() {
                Some(host) => {
                    Some(session.path().map_or(host.to_string(), |path| format!("{host}:{}", path.display())))
                },
                None => session.dir().map(PathExt::contract_home),
            };
            let location = location.map(|location| match location_width {
                _ if location.width() <= location_width => location,
                0 => String::new(),
                _ => format!("…{}", location.unicode_truncate_start(location_width - 1).0),
            });
            if let Some(location) = location.filter(|location| !location.is_empty()) {
                spans.push(Span::raw(" ".repeat(name_width.saturating_sub(titled(session)) + GAP)));
                spans.push(Span::styled(location, theme::MUTED));
            }
            Line::from(spans)
        });
        let list = ratatui::widgets::List::new(lines)
            .highlight_symbol(Span::styled(theme::HIGHLIGHT_SYMBOL, theme::ACCENT))
            .highlight_style(theme::SELECTED);
        StatefulWidget::render(list, area, buf, &mut self.state);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::{Color, Style};
    use rstest::rstest;

    use super::*;
    use crate::{
        config::{Config, SessionConfig},
        rex::{Host, ProgramState, RexSession},
        tui::fixtures::{sessions, sessions_of, text},
    };

    /// `sessions` matching `query`, drawn `width` wide with the first row highlighted.
    fn render(sessions: Sessions, query: &str, width: u16) -> Vec<String> {
        let mut list = List::new(sessions);
        list.filter(Scope::All, query);
        let area = Rect::new(0, 0, width, list.visible.len().max(1) as u16);
        let mut buf = Buffer::empty(area);

        list.render(area, &mut buf);

        text(&buf)
    }

    #[test]
    fn rows_show_the_icon_name_and_location_in_columns() {
        assert_eq!(
            render(sessions(), "", 40),
            ["▌ \u{f489} base", "  \u{f013} notes         /notes", "  \u{f07b} Projects/rag  /x/Projects/rag"]
        );
    }

    #[test]
    fn a_long_location_keeps_its_end() {
        assert_eq!(render(sessions(), "", 25)[2], "  \u{f07b} Projects/rag  …ts/rag");
    }

    #[rstest]
    #[case::blocked(&[ProgramState::Working, ProgramState::Blocked], "\u{f009e}", theme::WARNING)]
    #[case::error(&[ProgramState::Error], "\u{f0159}", theme::ERROR)]
    #[case::done(&[ProgramState::Done], "\u{f05e0}", theme::SUCCESS)]
    #[case::working(&[ProgramState::Working], "\u{f0996}", theme::ACCENT)]
    #[case::no_reports(&[], "\u{f489}", theme::SUCCESS)]
    fn a_running_rows_icon_shows_its_most_urgent_state(
        #[case] states: &[ProgramState],
        #[case] icon: &str,
        #[case] style: Style,
    ) {
        let session = RexSession::new("s1", "base").with_states(states);
        let mut list = List::new(sessions_of(vec![session], None, vec![]));
        list.filter(Scope::All, "");
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));

        list.render(buf.area, &mut buf);

        assert_eq!(text(&buf), [format!("▌ {icon} base")]);
        assert_eq!(buf[(2, 0)].fg, style.fg.unwrap());
    }

    #[test]
    fn a_host_session_shows_its_host_after_its_name_and_before_its_directory() {
        let config = Config {
            sessions: vec![SessionConfig {
                name: "api".into(),
                path: "~/api".into(),
                host: Some(Host::new("box")),
                ..SessionConfig::default()
            }],
            ..Config::default()
        };
        let web = RexSession {
            cwd: Some("/home/u/web".into()),
            home: Some("/home/u".into()),
            ..RexSession::new("s1", "web").on("box")
        };
        let sessions = Sessions::merge(&config, vec![web], None, vec![]);
        let mut list = List::new(sessions);
        list.filter(Scope::All, "");
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 2));

        list.render(buf.area, &mut buf);

        assert_eq!(text(&buf), ["▌ \u{f489} web@box  box:~/web", "  \u{f013} api@box  box:~/api"]);
        let colors: Vec<_> = (4..11).map(|x| buf[(x, 1)].fg).collect();
        let host = theme::HOST.fg.unwrap();
        assert_eq!(colors, [Color::Reset, Color::Reset, Color::Reset, host, host, host, host]);
        assert_eq!(buf[(13, 1)].fg, theme::MUTED.fg.unwrap());
    }

    #[test]
    fn the_current_session_is_tagged() {
        let sessions =
            sessions_of(vec![RexSession::new("me", "self"), RexSession::new("s2", "work")], Some("me"), vec![]);

        assert_eq!(render(sessions, "", 40), ["▌ \u{f489} self current", "  \u{f489} work"]);
    }

    #[rstest]
    #[case::no_entries(sessions_of(vec![], None, vec![]), "", "  no sessions")]
    #[case::no_matches(sessions(), "zzz", "  no matches")]
    fn an_empty_list_says_why(#[case] sessions: Sessions, #[case] query: &str, #[case] expected: &str) {
        assert_eq!(render(sessions, query, 40), [expected]);
    }

    #[test]
    fn names_keep_combining_marks_when_matching_the_base_letter() {
        let sessions = sessions_of(vec![RexSession::new("s1", "Cafe\u{301}")], None, vec![]);

        assert_eq!(render(sessions, "fe", 40), ["▌ \u{f489} Cafe\u{301}"]);
    }
}
