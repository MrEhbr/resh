//! Rex calls the picker makes on threads of their own, each sending its result as an [`Event`].

use std::{collections::HashSet, sync::mpsc::Sender, thread};

use super::event::Event;
use crate::{preview::Preview, rex};

/// Runs each call on a thread with that thread's Rex client: [`RexCli`](rex::RexCli) outside tests.
#[derive(Debug)]
pub(super) struct Runner {
    events: Sender<Event>,
    capturing: HashSet<Preview>,
}

impl Runner {
    pub(super) fn new(events: Sender<Event>) -> Self {
        Self { events, capturing: HashSet::new() }
    }

    /// Sends [`Event::Host`] with each host's sessions as that host answers.
    pub(super) fn list_hosts(&self) {
        let (hosts, events) = (rex::remote_sessions(), self.events.clone());
        thread::spawn(move || hosts.iter().for_each(|listed| drop(events.send(Event::Host(listed)))));
    }

    /// Sends [`Event::Captured`] with `preview`'s content, unless its capture runs already.
    pub(super) fn capture(&mut self, preview: Preview) {
        if !self.capturing.insert(preview.clone()) {
            return;
        }
        let events = self.events.clone();
        thread::spawn(move || {
            let content = preview.run(0, 0);
            drop(events.send(Event::Captured(preview, content)));
        });
    }

    /// Marks `preview`'s capture as finished.
    pub(super) fn captured(&mut self, preview: &Preview) {
        self.capturing.remove(preview);
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;
    use crate::{preview::Content, rex::SessionId};

    #[test]
    fn a_preview_is_captured_again_only_after_its_capture_finished() {
        let (sender, events) = mpsc::channel();
        let mut runner = Runner::new(sender);
        let preview = Preview::Screen { session: SessionId::new("s1"), block: None };
        let captured = || match events.recv_timeout(Duration::from_secs(1)) {
            Ok(Event::Captured(preview, Ok(Content::Terminal(screen)))) => Some((preview, screen)),
            _ => None,
        };

        runner.capture(preview.clone());
        runner.capture(preview.clone());
        let first = captured();
        let during = events.recv_timeout(Duration::from_millis(100)).is_ok();
        runner.captured(&preview);
        runner.capture(preview.clone());

        assert_eq!(first, Some((preview.clone(), "screen of s1".to_owned())));
        assert!(!during);
        assert_eq!(captured(), Some((preview, "screen of s1".to_owned())));
    }
}
