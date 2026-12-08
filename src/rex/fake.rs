use std::cell::{Cell, RefCell};

use super::{BlockId, NewSession, Rex, RexError, RexSession, SessionId};

/// Rex in memory: creating, killing and selecting sessions changes what it holds, and every pane
/// shows `screen of SESSION`. A method named by [`FakeRex::failing`] fails as it does when the app
/// has Remote Control off.
#[derive(Debug, Default)]
pub(crate) struct FakeRex {
    sessions: RefCell<Vec<RexSession>>,
    created: RefCell<Vec<NewSession>>,
    selected: RefCell<Option<SessionId>>,
    captures: Cell<usize>,
    failing: Option<&'static str>,
}

impl FakeRex {
    /// Sessions `s1`, `s2`, … labeled `labels`.
    pub(crate) fn running(labels: &[&str]) -> Self {
        let sessions = labels.iter().enumerate().map(|(i, label)| RexSession::new(&format!("s{}", i + 1), label));
        Self { sessions: RefCell::new(sessions.collect()), ..Self::default() }
    }

    /// Fails each call of `method`: `session.create` creates, `client.perform` selects.
    pub(crate) fn failing(self, method: &'static str) -> Self {
        Self { failing: Some(method), ..self }
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        self.sessions.borrow().iter().map(|s| s.label.clone()).collect()
    }

    /// The label of the session Rex shows.
    pub(crate) fn selected(&self) -> Option<String> {
        let selected = self.selected.borrow();
        self.sessions.borrow().iter().find(|s| Some(&s.session_id) == selected.as_ref()).map(|s| s.label.clone())
    }

    /// How many times a pane was captured.
    pub(crate) fn captures(&self) -> usize {
        self.captures.get()
    }

    /// What creating session `name` ran.
    pub(crate) fn created(&self, name: &str) -> Option<NewSession> {
        self.created.borrow().iter().find(|plan| plan.name == name).cloned()
    }

    fn call(&self, method: &'static str) -> Result<(), RexError> {
        match self.failing {
            Some(failing) if failing == method => {
                Err(RexError::Api { method, message: "remote control is off".into() })
            },
            _ => Ok(()),
        }
    }
}

impl Rex for FakeRex {
    fn sessions(&self) -> Result<Vec<RexSession>, RexError> {
        Ok(self.sessions.borrow().clone())
    }

    fn current_session(&self) -> Option<SessionId> {
        None
    }

    fn create(&self, plan: &NewSession) -> Result<SessionId, RexError> {
        self.call("session.create")?;
        let mut sessions = self.sessions.borrow_mut();
        let session = RexSession::new(&format!("s{}", sessions.len() + 1), &plan.name);
        let id = session.session_id.clone();
        sessions.push(session);
        self.created.borrow_mut().push(plan.clone());
        Ok(id)
    }

    fn capture(&self, session: &SessionId, _block: Option<&BlockId>) -> Result<Option<String>, RexError> {
        self.captures.set(self.captures.get() + 1);
        Ok(Some(format!("screen of {session}")))
    }

    fn kill(&self, session: &SessionId) -> Result<(), RexError> {
        self.sessions.borrow_mut().retain(|s| &s.session_id != session);
        Ok(())
    }

    fn select(&self, session: &SessionId) -> Result<(), RexError> {
        self.call("client.perform")?;
        *self.selected.borrow_mut() = Some(session.clone());
        Ok(())
    }
}
