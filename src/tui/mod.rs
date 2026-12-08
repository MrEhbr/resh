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
    session::{Scope, Session, Sessions},
};

/// Runs the picker on a terminal until a session is shown or the user quits: lists the sessions,
/// hands each event to the state, runs its action and draws it, capturing the selected session's
/// preview.
pub fn run(config: &Config, scope: Scope) -> Result<()> {
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "The picker needs a terminal; `resh list` prints the entries as text"
    );
    let mut startup = Some(info_span!("picker.startup").entered());
    let mut state = State::new(Sessions::gather(config)?, scope);
    let result = ratatui::try_init().context("Failed to open the terminal").and_then(|mut terminal| {
        let mut event = Event::Resized;
        loop {
            let failure = match state.handle(event) {
                None => None,
                Some(Action::Quit) => return Ok(()),
                Some(Action::Open(session)) => match Sessions::open(config, &session) {
                    Ok(()) => return Ok(()),
                    Err(error) => {
                        if let Err(reload_error) = reload(config, &mut state) {
                            warn!(error = %format!("{reload_error:#}"), "session list reload failed");
                        }
                        Some(error)
                    },
                },
                Some(Action::Discard(discard)) => discard.run().and_then(|()| reload(config, &mut state)).err(),
            };
            if let Some(error) = failure {
                warn!(error = %format!("{error:#}"), "picker action failed");
                state.status = Some(format!("{error:#}"));
            }
            debug_span!("picker.draw").in_scope(|| terminal.draw(|frame| ui::render(&mut state, frame)))?;
            drop(startup.take());
            event = event::read().context("Failed to read the terminal")?;
        }
    });
    ratatui::restore();
    result
}

fn reload(config: &Config, state: &mut State) -> Result<()> {
    state.reload(Sessions::gather(config)?);
    Ok(())
}

/// The picker's preview pane of `session`, drawn over `area`.
pub fn preview(session: &Session, area: Rect) -> Buffer {
    let mut buf = Buffer::empty(area);
    PreviewPane::new(Some(session), &mut Cache::default()).render(area, &mut buf);
    buf
}
