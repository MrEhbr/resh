//! What the preview pane showed, kept across draws.

use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

use crate::preview::{Content, Preview};

/// Age at which a host session's screen is captured again.
const REFRESH: Duration = Duration::from_millis(500);

/// A finished capture of a host session's screen.
pub(in crate::tui) type Captured = (Preview, anyhow::Result<Content>);

/// Folder and command previews by preview and pane size and, once [`Cache::capturing_hosts`], the
/// screens of sessions on hosts.
#[derive(Debug, Default)]
pub(in crate::tui) struct Cache {
    pub(super) shown: HashMap<(Preview, u16, u16), anyhow::Result<Content>>,
    pub(super) hosts: Option<HostScreens>,
}

impl Cache {
    /// A cache that captures host sessions' screens on threads of their own.
    pub(in crate::tui) fn capturing_hosts() -> Self {
        let (sender, receiver) = mpsc::channel();
        let hosts = HostScreens { screens: HashMap::new(), capturing: HashSet::new(), sender, receiver };
        Self { shown: HashMap::new(), hosts: Some(hosts) }
    }

    /// The screens being captured, when [`Cache::capturing_hosts`].
    pub(in crate::tui) fn host_screens(&self) -> Option<&HostScreens> {
        self.hosts.as_ref()
    }

    /// Keeps a finished capture.
    pub(in crate::tui) fn captured(&mut self, (preview, content): Captured) {
        if let Some(hosts) = &mut self.hosts {
            hosts.capturing.remove(&preview);
            hosts.screens.insert(preview, (content, Instant::now()));
        }
    }
}

/// The last screens of host sessions and the captures running, each on a thread with that thread's
/// Rex client: [`RexCli`](crate::rex::RexCli) outside tests.
#[derive(Debug)]
pub(in crate::tui) struct HostScreens {
    screens: HashMap<Preview, (anyhow::Result<Content>, Instant)>,
    capturing: HashSet<Preview>,
    sender: Sender<Captured>,
    receiver: Receiver<Captured>,
}

impl HostScreens {
    /// The last capture of `preview`; starts another when none runs and it is [`REFRESH`] old.
    pub(super) fn get(&mut self, preview: &Preview) -> Option<&anyhow::Result<Content>> {
        let stale = self.screens.get(preview).is_none_or(|(_, at)| at.elapsed() >= REFRESH);
        if stale && self.capturing.insert(preview.clone()) {
            let (preview, sender) = (preview.clone(), self.sender.clone());
            thread::spawn(move || {
                let content = preview.run(0, 0);
                drop(sender.send((preview, content)));
            });
        }
        self.screens.get(preview).map(|(content, _)| content)
    }

    /// A capture that has finished, if any.
    pub(in crate::tui) fn finished(&self) -> Option<Captured> {
        self.receiver.try_recv().ok()
    }

    pub(in crate::tui) fn busy(&self) -> bool {
        !self.capturing.is_empty()
    }
}
