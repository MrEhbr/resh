use ratatui::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};

use crate::{ext::StrExt, rex::ProgramStatus, tui::theme};

/// A status that waits on the user, above the preview: a bar in the state's color, its icon and
/// reversed state badge with the dimmed kind and app, the message below, then a blank row. Text
/// from the program is drawn without its control characters.
#[derive(Debug)]
pub(super) struct Callout<'a> {
    status: &'a ProgramStatus,
}

impl<'a> Callout<'a> {
    pub(super) fn new(status: &'a ProgramStatus) -> Self {
        Self { status }
    }

    pub(super) fn height(&self) -> u16 {
        2 + u16::from(self.status.msg.is_some())
    }
}

impl Widget for Callout<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let (icon, style) = theme::running(Some(self.status.state));
        let bar = || Span::styled("┃ ", style);
        let about = [&self.status.kind, &self.status.app]
            .into_iter()
            .flatten()
            .map(|s| s.without_controls())
            .collect::<Vec<_>>();
        let mut head = vec![
            bar(),
            Span::styled(icon, style),
            " ".into(),
            Span::styled(format!(" {} ", self.status.state.to_string().to_uppercase()), style.reversed().bold()),
        ];
        if !about.is_empty() {
            head.push(Span::styled(format!(" {}", about.join(" · ")), theme::MUTED));
        }
        let msg = self.status.msg.as_deref().map(|msg| Line::from(vec![bar(), Span::raw(msg.without_controls())]));
        Paragraph::new([Line::from(head)].into_iter().chain(msg).collect::<Vec<_>>()).render(area, buf);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::Modifier;
    use rstest::rstest;

    use super::*;
    use crate::{rex::ProgramState, tui::fixtures::text};

    fn draw_callout(status: &ProgramStatus) -> (Vec<String>, Buffer) {
        let callout = Callout::new(status);
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, callout.height()));
        callout.render(buf.area, &mut buf);
        (text(&buf), buf)
    }

    #[test]
    fn callout_shows_the_state_badge_kind_app_and_message() {
        let status = ProgramStatus {
            kind: Some("permission".into()),
            msg: Some("Approve file write?".into()),
            app: Some("claude-code".into()),
            ..ProgramStatus::new(ProgramState::Blocked)
        };

        let (rows, buf) = draw_callout(&status);

        assert_eq!(rows, ["┃ \u{f009e}  BLOCKED  permission · claude-code", "┃ Approve file write?", ""]);
        assert_eq!(buf[(0, 0)].fg, theme::WARNING.fg.unwrap());
        assert!(buf[(4, 0)].modifier.contains(Modifier::REVERSED));
    }

    #[rstest]
    #[case::bare(ProgramStatus::new(ProgramState::Done), &["┃ \u{f05e0}  DONE", ""])]
    #[case::control_characters_dropped(
        ProgramStatus { msg: Some("a\x1b[31mb\nc".into()), ..ProgramStatus::new(ProgramState::Error) },
        &["┃ \u{f0159}  ERROR", "┃ a[31mbc", ""]
    )]
    fn callout_shows_only_what_the_program_reported(#[case] status: ProgramStatus, #[case] expected: &[&str]) {
        assert_eq!(draw_callout(&status).0, expected);
    }
}
