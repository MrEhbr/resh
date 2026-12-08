//! The selected session's preview under a titled rule: one widget per kind of content, run while
//! drawing.

mod callout;
mod folder;
mod repo_summary;
mod terminal;

use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::Stylize,
    text::{Line, Span},
    widgets::{Block, Borders, Padding, Paragraph, Widget},
};
use tracing::{debug, field::Empty, instrument};

use self::{callout::Callout, folder::FolderView, terminal::Terminal};
use super::theme;
use crate::{ext::PathExt, preview::Content, session::Session};

/// A rule titled ` name  dir ` (the directory dimmed) above the session's preview, run at the
/// pane's inner size: a pane's screen or a command's output emulated, a directory's listing, or
/// the failure in red; no session shows the bare rule.
#[derive(Debug)]
pub(super) struct PreviewPane<'a> {
    session: Option<&'a Session>,
}

impl<'a> PreviewPane<'a> {
    pub(super) fn new(session: Option<&'a Session>) -> Self {
        Self { session }
    }
}

impl Widget for PreviewPane<'_> {
    #[instrument(level = "debug", name = "preview", skip_all, fields(session = self.session.map(Session::name), kind = Empty))]
    fn render(self, area: Rect, buf: &mut Buffer) {
        let title = self.session.map_or(Line::default(), |session| {
            let dir = session.dir().map_or(String::new(), |dir| format!("  {}", dir.contract_home()));
            Line::from(vec![" ".into(), session.name().bold(), Span::styled(dir, theme::MUTED), " ".into()])
        });
        let rule =
            Block::new().borders(Borders::TOP).border_style(theme::MUTED).title(title).padding(Padding::horizontal(1));
        let inner = rule.inner(area);
        rule.render(area, buf);
        let Some(session) = self.session else { return };
        let callout =
            session.running().and_then(|r| r.status.as_ref()).filter(|s| s.state.wants_user()).map(Callout::new);
        let [callout_area, size] =
            Layout::vertical([Constraint::Length(callout.as_ref().map_or(0, Callout::height)), Constraint::Fill(1)])
                .areas(inner);
        if let Some(callout) = callout {
            callout.render(callout_area, buf);
        }
        let preview = session.preview();
        tracing::Span::current().record("kind", <&str>::from(&preview));
        match preview.run(size.width, size.height) {
            Ok(Content::Terminal(raw)) => Terminal::new(&raw, true).render(size, buf),
            Ok(Content::Output(raw)) => Terminal::new(&raw, false).render(size, buf),
            Ok(Content::Folder(folder)) => FolderView::new(&folder).render(size, buf),
            Err(error) => {
                debug!(error = %format!("{error:#}"), "preview failed");
                Paragraph::new(format!("{error:#}")).style(theme::ERROR).render(size, buf);
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::fixtures::{previewing, sessions_of, text};

    fn draw(pane: PreviewPane) -> Vec<String> {
        let area = Rect::new(0, 0, 40, 2);
        let mut buf = Buffer::empty(area);
        pane.render(area, &mut buf);
        text(&buf)
    }

    #[test]
    fn title_names_the_session_and_its_directory_above_its_preview() {
        let sessions = previewing("/tmp", "echo hello");

        let rows = draw(PreviewPane::new(sessions.entries().first()));

        assert_eq!(rows, [" tmp  /tmp ─────────────────────────────", " hello"]);
    }

    #[test]
    fn a_directory_shows_its_listing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        let sessions = sessions_of(vec![], None, vec![dir.path().into()]);
        let area = Rect::new(0, 0, 40, 3);
        let mut buf = Buffer::empty(area);

        PreviewPane::new(sessions.entries().first()).render(area, &mut buf);

        let icon = |name: &str| devicons::FileIcon::from(name).icon;
        assert_eq!(&text(&buf)[1..], [format!(" {} src/", icon("src/")), format!(" {} a.txt", icon("a.txt"))]);
    }

    #[test]
    fn a_failed_preview_shows_its_error_in_red() {
        let sessions = sessions_of(vec![], None, vec!["/nonexistent/resh-preview".into()]);

        let mut buf = Buffer::empty(Rect::new(0, 0, 60, 2));
        PreviewPane::new(sessions.entries().first()).render(buf.area, &mut buf);

        assert!(text(&buf)[1].starts_with(" Failed to read /nonexistent/resh-preview"), "{:?}", text(&buf));
        assert_eq!(buf[(1, 1)].fg, theme::ERROR.fg.unwrap());
    }

    #[test]
    fn nothing_selected_shows_only_the_rule() {
        assert_eq!(draw(PreviewPane::new(None)), ["─".repeat(40), String::new()]);
    }
}
