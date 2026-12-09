//! The selected session's preview under a titled rule: one widget per kind of content, run while
//! drawing; only a pane's screen runs again on each draw, and a host session's comes from the
//! cache.

mod callout;
mod folder;
mod repo_summary;
mod terminal;

use std::collections::HashMap;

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
use crate::{
    ext::PathExt,
    preview::{Content, Preview},
    session::Session,
};

/// A rule titled ` name  dir ` (the directory dimmed) above the session's preview, run at the
/// pane's inner size: a pane's screen or a command's output emulated, a directory's listing, or
/// the failure in red; a host session's screen not yet captured shows nothing; no session shows the
/// bare rule.
#[derive(Debug)]
pub(super) struct PreviewPane<'a> {
    session: Option<&'a Session>,
    cache: &'a mut Cache,
}

impl<'a> PreviewPane<'a> {
    pub(super) fn new(session: Option<&'a Session>, cache: &'a mut Cache) -> Self {
        Self { session, cache }
    }
}

/// Folder and command previews by preview and pane size, and the last screens of host sessions.
#[derive(Debug, Default)]
pub(super) struct Cache {
    shown: HashMap<(Preview, u16, u16), anyhow::Result<Content>>,
    host_screens: HashMap<Preview, anyhow::Result<Content>>,
}

impl Cache {
    /// Whether no screen is stored for host session preview `preview`.
    pub(super) fn lacks(&self, preview: &Preview) -> bool {
        !self.host_screens.contains_key(preview)
    }

    /// Keeps a host session's screen to show instead of capturing it while drawing.
    pub(super) fn store(&mut self, preview: Preview, content: anyhow::Result<Content>) {
        self.host_screens.insert(preview, content);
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
        let run = |preview: &Preview| {
            preview.run(size.width, size.height).inspect_err(|e| debug!(error = %format!("{e:#}"), "preview failed"))
        };
        let mut captured = None;
        let content = match preview {
            preview if preview.on_host() => self.cache.host_screens.get(&preview),
            preview @ Preview::Screen { .. } => Some(&*captured.insert(run(&preview))),
            preview => Some(
                &*self
                    .cache
                    .shown
                    .entry((preview, size.width, size.height))
                    .or_insert_with_key(|(preview, ..)| run(preview)),
            ),
        };
        match content {
            Some(Ok(Content::Terminal(raw))) => Terminal::new(raw, true).render(size, buf),
            Some(Ok(Content::Output(raw))) => Terminal::new(raw, false).render(size, buf),
            Some(Ok(Content::Folder(folder))) => FolderView::new(folder).render(size, buf),
            Some(Err(error)) => Paragraph::new(format!("{error:#}")).style(theme::ERROR).render(size, buf),
            None => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        rex::{self, RexSession, fake::FakeRex},
        tui::fixtures::{previewing, sessions_of, text},
    };

    fn draw(pane: PreviewPane) -> Vec<String> {
        let area = Rect::new(0, 0, 40, 2);
        let mut buf = Buffer::empty(area);
        pane.render(area, &mut buf);
        text(&buf)
    }

    #[test]
    fn title_names_the_session_and_its_directory_above_its_preview() {
        let sessions = previewing("/tmp", "echo hello");

        let rows = draw(PreviewPane::new(sessions.entries().first(), &mut Cache::default()));

        assert_eq!(rows, [" tmp  /tmp ─────────────────────────────", " hello"]);
    }

    #[test]
    fn a_command_preview_runs_once_for_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = previewing(dir.path().to_str().unwrap(), "echo run >> runs; cat runs");
        let mut cache = Cache::default();

        draw(PreviewPane::new(sessions.entries().first(), &mut cache));
        let again = draw(PreviewPane::new(sessions.entries().first(), &mut cache));

        assert_eq!(again[1], " run");
        assert_eq!(std::fs::read_to_string(dir.path().join("runs")).unwrap(), "run\n");
    }

    #[test]
    fn a_running_session_is_captured_on_each_draw() {
        let rex = rex::set_client(FakeRex::running(&["base"]));
        let sessions = sessions_of(vec![RexSession::new("s1", "base")], None, vec![]);
        let mut cache = Cache::default();

        draw(PreviewPane::new(sessions.entries().first(), &mut cache));
        draw(PreviewPane::new(sessions.entries().first(), &mut cache));

        assert_eq!(rex.captures(), 2);
    }

    #[test]
    fn a_host_session_shows_the_screen_stored_for_it() {
        let sessions = sessions_of(vec![RexSession::new("s1", "api").on("box")], None, vec![]);
        let mut cache = Cache::default();

        let before = draw(PreviewPane::new(sessions.entries().first(), &mut cache));
        let lacked = cache.lacks(&sessions.entries()[0].preview());
        cache.store(sessions.entries()[0].preview(), Ok(Content::Terminal("screen of s1".into())));
        let after = draw(PreviewPane::new(sessions.entries().first(), &mut cache));

        assert_eq!((before[1].as_str(), lacked), ("", true));
        assert_eq!(after[1], " screen of s1");
    }

    #[test]
    fn a_local_session_is_captured_while_drawing() {
        let rex = rex::set_client(FakeRex::running(&["base"]));
        let sessions = sessions_of(vec![RexSession::new("s1", "base")], None, vec![]);

        let rows = draw(PreviewPane::new(sessions.entries().first(), &mut Cache::default()));

        assert_eq!((rows[1].as_str(), rex.captures()), (" screen of s1", 1));
    }
    #[test]
    fn a_directory_shows_its_listing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        let sessions = sessions_of(vec![], None, vec![dir.path().into()]);
        let area = Rect::new(0, 0, 40, 3);
        let mut buf = Buffer::empty(area);

        PreviewPane::new(sessions.entries().first(), &mut Cache::default()).render(area, &mut buf);

        let icon = |name: &str| devicons::FileIcon::from(name).icon;
        assert_eq!(&text(&buf)[1..], [format!(" {} src/", icon("src/")), format!(" {} a.txt", icon("a.txt"))]);
    }

    #[test]
    fn a_failed_preview_shows_its_error_in_red() {
        let sessions = sessions_of(vec![], None, vec!["/nonexistent/resh-preview".into()]);

        let mut buf = Buffer::empty(Rect::new(0, 0, 60, 2));
        PreviewPane::new(sessions.entries().first(), &mut Cache::default()).render(buf.area, &mut buf);

        assert!(text(&buf)[1].starts_with(" Failed to read /nonexistent/resh-preview"), "{:?}", text(&buf));
        assert_eq!(buf[(1, 1)].fg, theme::ERROR.fg.unwrap());
    }

    #[test]
    fn nothing_selected_shows_only_the_rule() {
        assert_eq!(draw(PreviewPane::new(None, &mut Cache::default())), ["─".repeat(40), String::new()]);
    }
}
