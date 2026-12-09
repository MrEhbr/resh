//! Events the picker handles: the terminal's and a tick, read on a thread of their own, and what
//! other threads send.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use ratatui::crossterm::event::{self as terminal, KeyEvent, KeyEventKind};

use crate::{
    preview::{Content, Preview},
    rex::RexSession,
};

/// Time between [`Event::Tick`]s.
const TICK: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub(super) enum Event {
    /// Sent first.
    Init,
    Key(KeyEvent),
    /// Time to redraw, capturing a running session's preview again.
    Tick,
    Resized,
    /// Reading the terminal failed; no terminal event or tick follows.
    Failed(io::Error),
    /// The sessions running on a host.
    Host(Vec<RexSession>),
    /// A host session's screen.
    Captured(Preview, anyhow::Result<Content>),
}

/// The terminal's events, a tick every [`TICK`], and what is sent with [`EventHandler::sender`], in
/// the order they arrive; reading the terminal stops when the handler is dropped.
#[derive(Debug)]
pub(super) struct EventHandler {
    sender: Sender<Event>,
    receiver: Receiver<Event>,
    stop: Arc<AtomicBool>,
}

impl EventHandler {
    pub(super) fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        drop(sender.send(Event::Init));
        Self::spawn_terminal_reader(sender.clone(), Arc::clone(&stop));
        Self { sender, receiver, stop }
    }

    pub(super) fn sender(&self) -> Sender<Event> {
        self.sender.clone()
    }

    pub(super) fn next(&self) -> Option<Event> {
        self.receiver.recv().ok()
    }

    /// Sends key presses, resizes and ticks until `stop` is set, without reading input after it is.
    fn spawn_terminal_reader(sender: Sender<Event>, stop: Arc<AtomicBool>) {
        thread::spawn(move || {
            let mut tick = Instant::now() + TICK;
            loop {
                let event = match terminal::poll(tick.saturating_duration_since(Instant::now())) {
                    _ if stop.load(Ordering::Relaxed) => return,
                    Ok(false) if Instant::now() < tick => continue,
                    Ok(false) => {
                        tick = Instant::now() + TICK;
                        Event::Tick
                    },
                    Ok(true) => match terminal::read() {
                        Ok(terminal::Event::Key(key)) if key.kind == KeyEventKind::Press => Event::Key(key),
                        Ok(terminal::Event::Resize(..)) => Event::Resized,
                        Ok(_) => continue,
                        Err(error) => Event::Failed(error),
                    },
                    Err(error) => Event::Failed(error),
                };
                let failed = matches!(event, Event::Failed(_));
                if sender.send(event).is_err() || failed {
                    return;
                }
            }
        });
    }
}

impl Drop for EventHandler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
