//! Shared test data for the picker modules.

use std::{path::PathBuf, sync::mpsc};

use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
};

use super::{event::Event, runner::Runner, state::State};
use crate::{
    config::{Config, SessionConfig, SessionDefaults, Template},
    rex::{RexSession, SessionId},
    session::{Scope, Sessions},
};

/// `base` (running), `notes` (configured, in `/notes`) and `Projects/rag` (zoxide, in
/// `/x/Projects/rag`).
pub(super) fn sessions() -> Sessions {
    let config = Config {
        sessions: vec![SessionConfig { name: "notes".into(), path: "/notes".into(), ..SessionConfig::default() }],
        ..Config::default()
    };
    Sessions::merge(&config, vec![RexSession::new("s1", "base")], None, vec!["/x/Projects/rag".into()])
}

/// The state of a picker of [`sessions`].
pub(super) fn state() -> State {
    State::new(sessions(), Scope::All, runner())
}

/// A runner whose events nobody reads.
pub(super) fn runner() -> Runner {
    Runner::new(mpsc::channel().0)
}

/// `running` sessions, resh's own being `current`, and zoxide `dirs`, without a config.
pub(super) fn sessions_of(running: Vec<RexSession>, current: Option<&str>, dirs: Vec<PathBuf>) -> Sessions {
    let current = current.map(SessionId::new);
    Sessions::merge(&Config::default(), running, current.as_ref(), dirs)
}

/// The state of a picker of [`sessions_of`].
pub(super) fn state_of(running: Vec<RexSession>, current: Option<&str>, dirs: Vec<PathBuf>) -> State {
    State::new(sessions_of(running, current, dirs), Scope::All, runner())
}

/// The zoxide directory `dir` with `preview` as its preview command.
pub(super) fn previewing(dir: &str, preview: &str) -> Sessions {
    let config = Config {
        defaults: SessionDefaults { preview: Some(Template::new(preview)), command: None },
        ..Config::default()
    };
    Sessions::merge(&config, vec![], None, vec![dir.into()])
}

/// The rows of `buf` as text, trailing spaces trimmed.
pub(super) fn text(buf: &Buffer) -> Vec<String> {
    buf.content
        .chunks(buf.area.width.into())
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>().trim_end().to_string())
        .collect()
}

pub(super) fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

pub(super) fn ctrl(c: char) -> Event {
    Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

pub(super) fn press(state: &mut State, code: KeyCode, times: usize) {
    (0..times).for_each(|_| drop(state.handle(key(code))));
}

pub(super) fn type_text(state: &mut State, text: &str) {
    text.chars().for_each(|c| drop(state.handle(key(KeyCode::Char(c)))));
}
