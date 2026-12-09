//! Interactive session picker: `event` reads the terminal, `state` handles each event and may
//! return an `Action`, the loop here runs the actions, and `ui` draws the state.

mod event;
#[cfg(test)]
mod fixtures;

mod list;
mod preview;
mod state;
mod theme;
mod ui;

use std::io::{self, IsTerminal};

use anyhow::{Context, Result, ensure};
use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use tracing::{debug_span, info_span, warn};

use self::{
    event::Event,
    preview::{Cache, PreviewPane},
    state::{Action, State},
};
use crate::{
    config::Config,
    rex::{self, RexSession},
    session::{Discard, Scope, Session, Sessions},
};

/// Runs the picker on a terminal until a session is shown or the user quits: lists this machine's
/// sessions and adds the hosts' when they arrive, hands each event to the state, runs its action
/// and draws it, capturing the selected session's preview, a host session's in the background.
pub fn run(config: &Config, scope: Scope) -> Result<()> {
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "The picker needs a terminal; `resh list` prints the entries as text"
    );
    let mut startup = Some(info_span!("picker.startup").entered());
    let mut state = State::new(Sessions::gather_with(config, Vec::new())?, scope);
    state.previews = Cache::capturing_hosts();
    let mut hosts = Some(rex::remote_sessions());
    let mut remote = Vec::new();
    let result = ratatui::try_init().context("Failed to open the terminal").and_then(|mut terminal| {
        let mut event = Event::Resized;
        loop {
            let failure = match event {
                Event::Host(listed) => {
                    remote.extend(listed);
                    reload(config, &remote, &mut state).err()
                },
                Event::HostsListed => {
                    hosts = None;
                    None
                },
                Event::Captured(captured) => {
                    state.previews.captured(captured);
                    None
                },
                event => match state.handle(event) {
                    None => None,
                    Some(Action::Quit) => return Ok(()),
                    Some(Action::Open(session)) => match Sessions::open(config, &session) {
                        Ok(()) => return Ok(()),
                        Err(error) => {
                            if let Err(reload_error) = reload(config, &remote, &mut state) {
                                warn!(error = %format!("{reload_error:#}"), "session list reload failed");
                            }
                            Some(error)
                        },
                    },
                    Some(Action::Discard(discard)) => discard
                        .run()
                        .and_then(|()| {
                            if let Discard::Kill(id) = &discard {
                                remote.retain(|s| &s.session_id != id);
                            }
                            reload(config, &remote, &mut state)
                        })
                        .err(),
                },
            };
            if let Some(error) = failure {
                warn!(error = %format!("{error:#}"), "picker action failed");
                state.status = Some(format!("{error:#}"));
            }
            debug_span!("picker.draw").in_scope(|| terminal.draw(|frame| ui::render(&mut state, frame)))?;
            drop(startup.take());
            event =
                event::read(hosts.as_ref(), state.previews.host_screens()).context("Failed to read the terminal")?;
        }
    });
    ratatui::restore();
    result
}

/// Lists this machine's sessions again, with `remote` as the hosts'.
fn reload(config: &Config, remote: &[RexSession], state: &mut State) -> Result<()> {
    state.reload(Sessions::gather_with(config, remote.to_vec())?);
    Ok(())
}

/// The picker's preview pane of `session`, drawn over `area`.
pub fn preview(session: &Session, area: Rect) -> Buffer {
    let mut buf = Buffer::empty(area);
    PreviewPane::new(Some(session), &mut Cache::default()).render(area, &mut buf);
    buf
}
