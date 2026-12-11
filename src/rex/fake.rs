use std::{
    cell::{Cell, RefCell},
    sync::mpsc::{self, Receiver},
};

use super::{BlockId, Host, NewSession, Rex, RexError, RexSession, SessionId};

/// Rex in memory: creating, killing and selecting sessions changes what it holds, and every pane
/// shows `screen of SESSION`. A method named by [`FakeRex::failing`] fails as it does when the app
/// has Remote Control off.
#[derive(Debug, Default)]
pub(crate) struct FakeRex {
    sessions: RefCell<Vec<RexSession>>,
    created: RefCell<Vec<NewSession>>,
    selected: RefCell<Option<SessionId>>,
    /// The session resh runs in.
    current: Option<SessionId>,
    captures: Cell<usize>,
    failing: Option<&'static str>,
    /// Left out of [`Rex::sessions`], as when its listing times out.
    unlisted: Option<Host>,
}

impl FakeRex {
    /// Sessions `s1`, `s2`, … labeled `labels`.
    pub(crate) fn running(labels: &[&str]) -> Self {
        Self::default().with(None, labels)
    }

    /// This Rex with sessions labeled `labels` on `host`'s server too.
    pub(crate) fn on_host(self, host: &str, labels: &[&str]) -> Self {
        self.with(Some(Host::new(host)), labels)
    }

    /// This Rex with resh running in session `id`.
    pub(crate) fn inside(self, id: &str) -> Self {
        Self { current: Some(SessionId::new(id)), ..self }
    }

    /// This Rex leaving `host`'s sessions out of its listing.
    pub(crate) fn unlisting(self, host: &str) -> Self {
        Self { unlisted: Some(Host::new(host)), ..self }
    }

    /// Fails each call of `method`: `session.create` creates, `client.perform` selects,
    /// `target.resolve` finds.
    pub(crate) fn failing(self, method: &'static str) -> Self {
        Self { failing: Some(method), ..self }
    }

    /// Each session's name, `label@host` on a host.
    pub(crate) fn labels(&self) -> Vec<String> {
        self.sessions.borrow().iter().map(RexSession::name).collect()
    }

    /// The name of the session Rex shows, `label@host` on a host.
    pub(crate) fn selected(&self) -> Option<String> {
        let selected = self.selected.borrow();
        self.sessions.borrow().iter().find(|s| Some(&s.session_id) == selected.as_ref()).map(RexSession::name)
    }

    /// How many times a pane was captured.
    pub(crate) fn captures(&self) -> usize {
        self.captures.get()
    }

    /// What creating session `name` ran.
    pub(crate) fn created(&self, name: &str) -> Option<NewSession> {
        self.created.borrow().iter().find(|plan| plan.name == name).cloned()
    }

    fn with(self, host: Option<Host>, labels: &[&str]) -> Self {
        for label in labels {
            self.push(host.clone(), label);
        }
        self
    }

    fn push(&self, host: Option<Host>, label: &str) -> SessionId {
        let mut sessions = self.sessions.borrow_mut();
        let mut session = RexSession::new(&format!("s{}", sessions.len() + 1), label);
        session.session_id = session.session_id.on(host);
        let id = session.session_id.clone();
        sessions.push(session);
        id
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
        Ok(self.sessions.borrow().iter().filter(|s| s.session_id.host().is_none()).cloned().collect())
    }

    /// Sends every listed host's sessions at once.
    fn remote_sessions(&self) -> Receiver<Vec<RexSession>> {
        let sessions = self.sessions.borrow();
        let listed = |host: Option<&Host>| host.is_some() && host != self.unlisted.as_ref();
        let (sender, receiver) = mpsc::channel();
        drop(sender.send(sessions.iter().filter(|s| listed(s.session_id.host())).cloned().collect()));
        receiver
    }

    fn current_session(&self) -> Option<SessionId> {
        self.current.clone()
    }

    fn find(&self, host: &Host, label: &str) -> Result<Option<SessionId>, RexError> {
        self.call("target.resolve")?;
        let sessions = self.sessions.borrow();
        let found = sessions.iter().find(|s| s.session_id.host() == Some(host) && s.label == label);
        Ok(found.map(|s| s.session_id.clone()))
    }

    fn create(&self, plan: &NewSession) -> Result<SessionId, RexError> {
        self.call("session.create")?;
        self.created.borrow_mut().push(plan.clone());
        Ok(self.push(plan.host.clone(), &plan.name))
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
