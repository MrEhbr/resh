//! Events the picker handles, read from the terminal.

use std::{io, time::Duration};

use ratatui::crossterm::event::{self as terminal, KeyEvent, KeyEventKind};

/// Time without input before an [`Event::Tick`].
const TICK: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub(super) enum Event {
    Key(KeyEvent),
    /// Time to redraw, capturing a running session's preview again.
    Tick,
    Resized,
}

/// Waits for the next key press or resize, or returns [`Event::Tick`] after [`TICK`] without one.
pub(super) fn read() -> io::Result<Event> {
    loop {
        if !terminal::poll(TICK)? {
            return Ok(Event::Tick);
        }
        match terminal::read()? {
            terminal::Event::Key(key) if key.kind == KeyEventKind::Press => return Ok(Event::Key(key)),
            terminal::Event::Resize(..) => return Ok(Event::Resized),
            _ => {},
        }
    }
}
