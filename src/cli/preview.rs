use std::io::{self, IsTerminal, Write};

use anyhow::{Context, Result};
use clap::Parser;
use clap_complete::engine::ArgValueCompleter;
use ratatui::{
    backend::IntoCrossterm,
    buffer::{Buffer, Cell},
    crossterm::{queue, style::PrintStyledContent, terminal},
    layout::Rect,
    style::{Color, Style},
};
use tracing::instrument;
use unicode_width::UnicodeWidthStr;

use super::connect::complete_name;
use crate::{config::Config, session::Sessions, tui};

/// Width and height of the preview when stdout is not a terminal.
const DETACHED_SIZE: (u16, u16) = (80, 24);

#[derive(Debug, Parser)]
pub struct Args {
    /// Session name, as `resh list` prints it
    #[arg(add = ArgValueCompleter::new(complete_name))]
    pub name: String,
}

/// Prints the picker's preview of the session `name`: on a terminal styled, as wide as it and one
/// row shorter; elsewhere as plain text, 80 by 24.
#[instrument(name = "cmd.preview", skip_all)]
pub fn run(config: &Config, args: Args) -> Result<()> {
    let sessions = Sessions::gather(config)?;
    let session = sessions.named(&args.name).with_context(|| format!("No session named `{}`", args.name))?;
    let stdout = io::stdout();
    let styled = stdout.is_terminal();
    let (width, height) = match terminal::size() {
        Ok((width, height)) if styled => (width, height.saturating_sub(1).max(1)),
        _ => DETACHED_SIZE,
    };
    let buf = tui::preview(session, Rect::new(0, 0, width, height));
    match write(&buf, styled, stdout.lock()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}

/// Writes `buf` a row per line: each run of equally styled cells in its style when `styled`, else
/// plain text without trailing spaces.
fn write(buf: &Buffer, styled: bool, mut out: impl Write) -> io::Result<()> {
    let area = buf.area;
    for y in area.top()..area.bottom() {
        let mut runs: Vec<(Style, String)> = Vec::new();
        let mut covered = 0;
        for x in area.left()..area.right() {
            let cell = &buf[(x, y)];
            if covered > 0 {
                covered -= 1;
                continue;
            }
            covered = cell.symbol().width().saturating_sub(1);
            let style = style_of(cell);
            match runs.last_mut() {
                Some((run, text)) if *run == style => text.push_str(cell.symbol()),
                _ => runs.push((style, cell.symbol().to_owned())),
            }
        }
        if styled {
            for (style, text) in runs {
                queue!(out, PrintStyledContent(style.into_crossterm().apply(text)))?;
            }
            writeln!(out)?;
        } else {
            let line: String = runs.into_iter().map(|(_, text)| text).collect();
            writeln!(out, "{}", line.trim_end())?;
        }
    }
    Ok(())
}

/// The cell's modifiers and its colors other than the terminal's defaults.
fn style_of(cell: &Cell) -> Style {
    let color = |color: Color| Some(color).filter(|c| *c != Color::Reset);
    Style { fg: color(cell.fg), bg: color(cell.bg), add_modifier: cell.modifier, ..Style::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cli::NOTES,
        rex::{self, fake::FakeRex},
    };

    fn written(buf: &Buffer, styled: bool) -> String {
        let mut out = Vec::new();
        write(buf, styled, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn plain_text_keeps_wide_characters_once_and_drops_trailing_spaces() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 2));
        buf.set_string(0, 0, "コb", Style::new());

        assert_eq!(written(&buf, false), "コb\n\n");
    }

    #[test]
    fn styled_text_wraps_each_run_in_its_style() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 1));
        buf.set_string(0, 0, "a", Style::new().bold());
        buf.set_string(1, 0, "bc", Style::new());

        assert_eq!(written(&buf, true), "\x1b[1ma\x1b[0mbc\n");
    }

    #[test]
    fn preview_of_a_running_session_shows_its_screen() {
        rex::set_client(FakeRex::running(&["base"]));
        let config = Config::from_text(NOTES).unwrap();
        let sessions = Sessions::gather(&config).unwrap();
        let buf = tui::preview(sessions.named("base").unwrap(), Rect::new(0, 0, 30, 2));

        assert_eq!(written(&buf, false).lines().nth(1), Some(" screen of s1"));
    }

    #[test]
    fn preview_of_an_unknown_name_fails() {
        rex::set_client(FakeRex::running(&["base"]));

        let error = run(&Config::from_text(NOTES).unwrap(), Args { name: "nope".into() }).unwrap_err();

        assert_eq!(error.to_string(), "No session named `nope`");
    }
}
