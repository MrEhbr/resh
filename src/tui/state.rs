//! The picker's state and its transitions, without I/O.

use ratatui::crossterm::event::{self as terminal, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{Input, backend::crossterm::EventHandler};

use super::{event::Event, list::List, preview::Cache, runner::Runner};
use crate::{
    preview::Preview,
    session::{Discard, Scope, Session, Sessions},
};

/// Work the picker hands to the loop.
#[derive(Debug, PartialEq)]
pub(super) enum Action {
    Quit,
    /// Switch to the session, creating it first when it is a spec.
    Open(Session),
    Discard(Discard),
}

#[derive(Debug)]
pub(super) struct State {
    pub(super) scope: Scope,
    pub(super) query: Input,
    /// All the sessions, the ones the scope and query match, and the highlighted row.
    pub(super) list: List,
    /// A failure, shown in place of the key hints until the next key.
    pub(super) status: Option<String>,
    /// What the preview pane showed, kept across draws.
    pub(super) previews: Cache,
    runner: Runner,
}

impl State {
    pub(super) fn new(sessions: Sessions, scope: Scope, runner: Runner) -> Self {
        let mut list = List::new(sessions);
        list.filter(scope, "");
        Self { scope, query: Input::default(), list, status: None, previews: Cache::default(), runner }
    }

    /// Applies `event` and returns the action a key asks for: lists the hosts' sessions on
    /// [`Event::Init`], captures the selected host session's screen again on [`Event::Tick`], keeps
    /// each [`Event::Captured`], and captures a newly selected host session's screen.
    pub(super) fn handle(&mut self, event: Event) -> Option<Action> {
        match event {
            Event::Init => self.runner.list_hosts(),
            Event::Tick => self.capture_selected(true),
            Event::Captured(preview, content) => {
                self.runner.captured(&preview);
                self.previews.store(preview, content);
            },
            Event::Key(key) => {
                let action = self.handle_key(key);
                self.capture_selected(false);
                return action;
            },
            Event::Resized | Event::Failed(_) | Event::Host(_) => {},
        }
        None
    }

    /// Captures the selected session's screen when it is on a host and, unless `again`, none is
    /// stored for it.
    fn capture_selected(&mut self, again: bool) {
        let wanted = |preview: &Preview| preview.on_host() && (again || self.previews.lacks(preview));
        if let Some(preview) = self.list.selected().map(Session::preview).filter(wanted) {
            self.runner.capture(preview);
        }
    }

    /// Applies a key and returns the action it asks for; a new scope or query lists its matches
    /// from the top.
    fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        self.status = None;
        let (scope, query) = (self.scope, self.query.value().to_owned());
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match (key.code, ctrl) {
            (KeyCode::Esc, _) | (KeyCode::Char('c'), true) => return Some(Action::Quit),
            (KeyCode::Enter, _) => {
                return self.list.selected().cloned().map(Action::Open);
            },
            (KeyCode::Char('d'), true) => match (self.discard(), self.list.selected()) {
                (Some(discard), _) => return Some(Action::Discard(discard)),
                (None, Some(session)) => self.status = Some(format!("{} isn't running", session.name())),
                (None, None) => {},
            },
            (KeyCode::Up, _) | (KeyCode::Char('p' | 'k'), true) => self.list.move_by(-1),
            (KeyCode::Down, _) | (KeyCode::Char('n' | 'j'), true) => self.list.move_by(1),
            (KeyCode::Home, _) => self.list.first(),
            (KeyCode::End, _) => self.list.last(),
            (KeyCode::Tab, _) => self.scope = self.scope.cycle(1),
            (KeyCode::BackTab, _) => self.scope = self.scope.cycle(-1),
            _ => {
                self.query.handle_event(&terminal::Event::Key(key));
            },
        }
        if self.scope != scope || self.query.value() != query {
            self.list.filter(self.scope, self.query.value());
            self.list.first();
        }
        None
    }

    /// What ctrl-d does to the selected session.
    pub(super) fn discard(&self) -> Option<Discard> {
        self.list.selected()?.discard()
    }

    /// Replaces the sessions, keeping the selected one highlighted when it is still listed, and
    /// captures the screen of a newly selected host session.
    pub(super) fn reload(&mut self, sessions: Sessions) {
        let selected = self.list.selected().map(Session::key);
        self.list.sessions = sessions;
        self.list.filter(self.scope, self.query.value());
        if let Some(key) = selected {
            self.list.select(&key);
        }
        self.capture_selected(false);
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use rstest::rstest;

    use super::*;
    use crate::{
        config::Config,
        rex::{RexSession, SessionId},
        session::SessionKey,
        tui::fixtures::{ctrl, key, press, runner, sessions, sessions_of, state, type_text},
    };

    fn names(state: &State) -> Vec<&str> {
        state.list.visible.iter().map(|m| state.list.sessions.entries()[m.index as usize].name()).collect()
    }

    fn selected_name(state: &State) -> Option<&str> {
        state.list.selected().map(Session::name)
    }

    #[rstest]
    #[case::running(KeyCode::Tab, 1, &["base"])]
    #[case::config(KeyCode::Tab, 2, &["notes"])]
    #[case::zoxide(KeyCode::Tab, 3, &["Projects/rag"])]
    #[case::wraps_to_all(KeyCode::Tab, 4, &["base", "notes", "Projects/rag"])]
    #[case::back_tab_wraps_to_zoxide(KeyCode::BackTab, 1, &["Projects/rag"])]
    fn tab_cycles_the_scope(#[case] code: KeyCode, #[case] presses: usize, #[case] expected: &[&str]) {
        let mut state = state();

        press(&mut state, code, presses);

        assert_eq!(names(&state), expected);
    }

    #[test]
    fn a_selected_host_session_is_captured_once_until_a_tick_captures_it_again() {
        let (sender, events) = mpsc::channel();
        let host_session = sessions_of(vec![RexSession::new("s1", "api").on("box")], None, vec![]);
        let mut state = State::new(host_session, Scope::All, Runner::new(sender));
        let next = |wait| events.recv_timeout(Duration::from_millis(wait)).ok();

        state.handle(key(KeyCode::Down));
        let first = next(1000).unwrap();
        state.handle(first);
        state.handle(key(KeyCode::Down));
        let after_a_key = next(100);
        state.handle(Event::Tick);
        let after_a_tick = next(1000);

        assert!(after_a_key.is_none());
        assert!(matches!(after_a_tick, Some(Event::Captured(_, Ok(_)))));
    }
    #[test]
    fn the_picker_opens_on_its_scope_and_cycles_from_there() {
        let mut state = State::new(sessions(), Scope::Config, runner());
        assert_eq!(names(&state), ["notes"]);

        press(&mut state, KeyCode::Tab, 1);

        assert_eq!(names(&state), ["Projects/rag"]);
    }

    #[rstest]
    #[case::backspace(key(KeyCode::Backspace), &["Projects/rag"])]
    #[case::ctrl_u_clears(ctrl('u'), &["base", "notes", "Projects/rag"])]
    fn editing_the_query_filters_again(#[case] edit: Event, #[case] expected: &[&str]) {
        let mut state = state();
        type_text(&mut state, "ragx");
        assert!(names(&state).is_empty());

        state.handle(edit);

        assert_eq!(names(&state), expected);
    }

    #[test]
    fn selection_wraps_around() {
        let mut state = state();

        state.handle(key(KeyCode::Up));

        assert_eq!(selected_name(&state), Some("Projects/rag"));
    }

    #[rstest]
    #[case::home_goes_to_the_first_row(KeyCode::Home, Some("base"))]
    #[case::end_goes_to_the_last_row(KeyCode::End, Some("Projects/rag"))]
    fn home_and_end_jump_to_the_ends(#[case] code: KeyCode, #[case] expected: Option<&str>) {
        let mut state = state();
        state.handle(key(KeyCode::Down));

        state.handle(key(code));

        assert_eq!(selected_name(&state), expected);
        assert_eq!(state.query.value(), "");
    }

    #[rstest]
    #[case::home(KeyCode::Home)]
    #[case::end(KeyCode::End)]
    fn home_and_end_select_nothing_without_rows(#[case] code: KeyCode) {
        let mut state = state();
        type_text(&mut state, "zzz");

        state.handle(key(code));

        assert_eq!(state.list.selected(), None);
    }

    #[test]
    fn enter_opens_the_selected_session() {
        let Some(Action::Open(session)) = state().handle(key(KeyCode::Enter)) else { panic!("expected Open") };

        assert_eq!(session.key(), SessionKey::Id(SessionId::new("s1")));
    }

    #[test]
    fn a_key_clears_the_failure() {
        let mut state = state();
        state.status = Some("boom".into());

        state.handle(key(KeyCode::Down));

        assert_eq!(state.status, None);
    }

    #[rstest]
    #[case::running(state(), 0, Some(Action::Discard(Discard::Kill(SessionId::new("s1")))))]
    #[case::configured(state(), 1, None)]
    #[case::zoxide(state(), 2, Some(Action::Discard(Discard::Forget("/x/Projects/rag".into()))))]
    fn ctrl_d_kills_a_running_session_or_forgets_a_zoxide_directory(
        #[case] mut state: State,
        #[case] down: usize,
        #[case] expected: Option<Action>,
    ) {
        press(&mut state, KeyCode::Down, down);

        let action = state.handle(ctrl('d'));

        assert_eq!(state.status.is_some(), expected.is_none());
        assert_eq!(action, expected);
    }

    #[test]
    fn reload_keeps_the_selected_entry() {
        let mut state = state();
        state.handle(key(KeyCode::Down));
        state.handle(key(KeyCode::Down));

        state.reload(Sessions::merge(&Config::default(), vec![], None, vec!["/x/Projects/rag".into()]));

        assert_eq!(selected_name(&state), Some("Projects/rag"));
    }

    #[rstest]
    #[case::esc(key(KeyCode::Esc))]
    #[case::ctrl_c(ctrl('c'))]
    fn esc_and_ctrl_c_quit(#[case] quit: Event) {
        assert_eq!(state().handle(quit), Some(Action::Quit));
    }
}
