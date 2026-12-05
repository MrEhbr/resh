use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use tui_term::widget::{Cursor, PseudoTerminal};
use vt100::{Parser, Screen};

/// Width of the emulated terminal; the pane clips each row.
const COLUMNS: u16 = 512;

/// Output with escape sequences, emulated by vt100 at the area's height: its last screenful when
/// `live`, else its first; the cursor is hidden.
#[derive(Debug)]
pub(super) struct Terminal<'a> {
    raw: &'a str,
    live: bool,
}

impl<'a> Terminal<'a> {
    pub(super) fn new(raw: &'a str, live: bool) -> Self {
        Self { raw, live }
    }

    /// `raw` emulated on a terminal `rows` high and [`COLUMNS`] wide, showing its last screenful
    /// when `live`, else its first; the result keeps no scrollback.
    fn emulate(raw: &str, rows: u16, live: bool) -> Screen {
        let rows = rows.max(1);
        let emulate = |bytes: &[u8], scrollback| {
            let mut parser = Parser::new(rows, COLUMNS, scrollback);
            parser.process(bytes);
            parser
        };
        let text = raw.trim_end_matches('\n');
        if live {
            let mut tail: Vec<&str> = text.rsplit('\n').take(rows.into()).collect();
            tail.reverse();
            return emulate(tail.join("\r\n").as_bytes(), 0).screen().clone();
        }
        let head = text.split('\n').take(rows.into()).collect::<Vec<_>>().join("\r\n");
        // Upper bound on the wrapped rows of `head`.
        let scrollback = head.len() / usize::from(COLUMNS) + usize::from(rows);
        let mut parser = emulate(head.as_bytes(), scrollback);
        parser.screen_mut().set_scrollback(scrollback);
        emulate(&parser.screen().contents_formatted(), 0).screen().clone()
    }
}

impl Widget for Terminal<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let mut cursor = Cursor::default();
        cursor.hide();
        PseudoTerminal::new(&Self::emulate(self.raw, area.height, self.live)).cursor(cursor).render(area, buf);
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::tui::fixtures::text;

    fn rows(screen: &Screen) -> Vec<String> {
        screen.rows(0, screen.size().1).collect()
    }

    #[rstest]
    #[case::live_keeps_the_last_screenful(true, &["c", "d"])]
    #[case::static_keeps_the_first_screenful(false, &["a", "b"])]
    fn emulation_shows_one_end_of_long_output(#[case] live: bool, #[case] expected: &[&str]) {
        assert_eq!(rows(&Terminal::emulate("a\nb\nc\nd\n", 2, live)), expected);
    }

    #[test]
    fn static_output_shows_the_start_of_a_wrapped_line() {
        let line = "a".repeat(COLUMNS.into()) + &"b".repeat(20 * usize::from(COLUMNS));
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 2));

        Terminal::new(&line, false).render(buf.area, &mut buf);

        assert_eq!(text(&buf), ["aaa", "bbb"]);
    }

    #[test]
    fn long_lines_stay_whole_for_the_pane_to_clip() {
        let line = "x".repeat(300);

        assert_eq!(rows(&Terminal::emulate(&line, 1, false)), [line]);
    }
}
