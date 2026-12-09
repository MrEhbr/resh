//! Events the picker handles, read from the terminal, host listings and host screen captures.

use std::{
    io,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

use ratatui::crossterm::event::{self as terminal, KeyEvent, KeyEventKind};

use super::preview::{Captured, HostScreens};
use crate::rex::RexSession;

/// Time without input before an [`Event::Tick`].
const TICK: Duration = Duration::from_secs(1);

/// Time between checks for host listings and captures while some are pending.
const BACKGROUND_POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub(super) enum Event {
    Key(KeyEvent),
    /// Time to redraw, capturing a running session's preview again.
    Tick,
    Resized,
    /// The sessions running on a host.
    Host(Vec<RexSession>),
    /// Every host has answered or failed.
    HostsListed,
    /// A host session's screen.
    Captured(Captured),
}

/// Waits for the next key press, resize, host listing while `hosts` is open, or capture of
/// `screens`; returns [`Event::Tick`] after [`TICK`] without one.
pub(super) fn read(hosts: Option<&Receiver<Vec<RexSession>>>, screens: Option<&HostScreens>) -> io::Result<Event> {
    let deadline = Instant::now() + TICK;
    loop {
        match hosts.map(Receiver::try_recv) {
            Some(Ok(sessions)) => return Ok(Event::Host(sessions)),
            Some(Err(TryRecvError::Disconnected)) => return Ok(Event::HostsListed),
            Some(Err(TryRecvError::Empty)) | None => {},
        }
        if let Some(captured) = screens.and_then(HostScreens::finished) {
            return Ok(Event::Captured(captured));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let waiting = hosts.is_some() || screens.is_some_and(HostScreens::busy);
        let wait = if waiting { left.min(BACKGROUND_POLL) } else { left };
        if !terminal::poll(wait)? {
            if left <= wait {
                return Ok(Event::Tick);
            }
            continue;
        }
        match terminal::read()? {
            terminal::Event::Key(key) if key.kind == KeyEventKind::Press => return Ok(Event::Key(key)),
            terminal::Event::Resize(..) => return Ok(Event::Resized),
            _ => {},
        }
    }
}
