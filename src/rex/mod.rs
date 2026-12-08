//! Calls Rex through the [`Rex`] client set on this thread, by default [`RexCli`], which calls
//! the Rex control API through `rex`.

mod api;
mod error;
#[cfg(test)]
pub(crate) mod fake;
mod ids;

use std::{
    cell::RefCell,
    fmt,
    io::Write,
    process::{Command, Stdio},
    rc::Rc,
};

use serde::de::DeserializeOwned;
use tracing::{info, instrument, trace, warn};

use self::{
    api::{
        Method,
        client::{ListApps, SelectSession},
        session::{CreateSession, DestroySession, FocusWindow, SessionList, ViewSession},
        target::{Resolve, TargetKind},
        terminal::{FormatVt, InBlock},
    },
    ids::ClientId,
};
pub use self::{
    api::{
        session::{NewSession, NewWindow, RexSession},
        terminal::{ProgramState, ProgramStatus},
    },
    error::RexError,
    ids::{BlockId, SessionId},
};

type Result<T> = std::result::Result<T, RexError>;

thread_local! {
    /// [`RexCli`], or an empty [`FakeRex`](fake::FakeRex) in tests.
    static CLIENT: RefCell<Rc<dyn Rex>> = RefCell::new({
        #[cfg(not(test))]
        let client = Rc::new(RexCli);
        #[cfg(test)]
        let client = Rc::new(fake::FakeRex::default());
        client
    });
}

/// Sends this thread's calls to `rex` from now on, returning it to read back.
#[cfg(test)]
pub(crate) fn set_client<R: Rex + 'static>(rex: R) -> Rc<R> {
    let rex = Rc::new(rex);
    CLIENT.set(rex.clone());
    rex
}

fn client() -> Rc<dyn Rex> {
    CLIENT.with_borrow(Rc::clone)
}

/// [`Rex::sessions`] of this thread's client.
pub fn sessions() -> Result<Vec<RexSession>> {
    client().sessions()
}

/// [`Rex::current_session`] of this thread's client.
pub fn current_session() -> Option<SessionId> {
    client().current_session()
}

/// [`Rex::create`] of this thread's client.
pub fn create(plan: &NewSession) -> Result<SessionId> {
    client().create(plan)
}

/// [`Rex::capture`] of this thread's client.
pub fn capture(session: &SessionId, block: Option<&BlockId>) -> Result<Option<String>> {
    client().capture(session, block)
}

/// [`Rex::kill`] of this thread's client.
pub fn kill(session: &SessionId) -> Result<()> {
    client().kill(session)
}

/// [`Rex::select`] of this thread's client.
pub fn select(session: &SessionId) -> Result<()> {
    client().select(session)
}

/// The Rex operations resh uses.
pub trait Rex: fmt::Debug {
    /// Every session with the states its programs reported.
    fn sessions(&self) -> Result<Vec<RexSession>>;

    /// The session holding this process's pane, when running inside Rex.
    fn current_session(&self) -> Option<SessionId>;

    /// Creates the session with all its tabs, each typing its command into a shell, then focuses
    /// the first tab. Only a failure to create the session is an error.
    fn create(&self, plan: &NewSession) -> Result<SessionId>;

    /// The end of the screen and scrollback of the session's pane `block`, else of its focused
    /// pane, as escape sequences; `None` when no `block` is given and the session has no focused
    /// pane.
    fn capture(&self, session: &SessionId, block: Option<&BlockId>) -> Result<Option<String>>;

    fn kill(&self, session: &SessionId) -> Result<()>;

    /// Shows the session in the Rex app.
    fn select(&self, session: &SessionId) -> Result<()>;
}

/// [`Rex`] through the `rex` command on `PATH`; switching needs Remote Control enabled in the app.
#[derive(Debug, Clone, Copy, Default)]
pub struct RexCli;

impl Rex for RexCli {
    /// All in one `rex do`.
    fn sessions(&self) -> Result<Vec<RexSession>> {
        Ok(script::<SessionList>(include_str!("sessions.lua"))?.sessions)
    }

    fn current_session(&self) -> Option<SessionId> {
        let block = std::env::var("REX_BLOCK").ok()?;
        match call(&Resolve::new(TargetKind::Session, &block)) {
            Ok(resolved) => resolved.session_id(),
            Err(error) => {
                warn!(%error, block, "current session unknown");
                None
            },
        }
    }

    fn create(&self, plan: &NewSession) -> Result<SessionId> {
        let created = call(&CreateSession::from(plan))?;
        info!(name = %plan.name, id = %created.session_id, tabs = plan.windows.len() + 1, "session created");

        if let [main, _, ..] = created.initial_windows.as_slice()
            && let Err(error) = call(&FocusWindow { session_id: &created.session_id, window_id: &main.window_id })
        {
            warn!(%error, "first tab not focused");
        }
        Ok(created.session_id)
    }

    fn capture(&self, session: &SessionId, block: Option<&BlockId>) -> Result<Option<String>> {
        let view;
        let block = match block {
            Some(block) => block,
            None => {
                view = call(&ViewSession { session_id: session })?;
                let Some(block) = view.focused_block() else { return Ok(None) };
                block
            },
        };
        let screen = call(&InBlock { session_id: session, block_id: block, args: FormatVt::PART })?;
        let Some(mut read) = screen.tail() else { return Ok(Some(screen.content)) };
        let mut text = if read.offset == screen.content.len() as u64 { screen.content } else { String::new() };
        loop {
            let part = call(&InBlock { session_id: session, block_id: block, args: &read })?;
            text.push_str(&part.data);
            if part.eof || part.data.is_empty() {
                return Ok(Some(text));
            }
            read.offset += part.data.len() as u64;
        }
    }

    fn kill(&self, session: &SessionId) -> Result<()> {
        call(&DestroySession { session_id: session }).map(drop)
    }

    fn select(&self, session: &SessionId) -> Result<()> {
        call(&SelectSession::new(&app()?, session)).map(drop)
    }
}

/// The Rex app that `REX_CLIENT` names, else the only one connected.
fn app() -> Result<ClientId> {
    match std::env::var("REX_CLIENT") {
        Ok(name) => call(&Resolve::new(TargetKind::Client, &name))?.client_id().ok_or(RexError::UnknownApp(name)),
        Err(_) => call(&ListApps::ALL)?.only_connected(),
    }
}

/// What the Lua `code` returns, from `rex do` reading it on stdin with no default target block.
#[instrument(level = "debug", name = "rex.do", skip_all)]
fn script<T: DeserializeOwned>(code: &str) -> Result<T> {
    const METHOD: &str = "do";
    let mut child = Command::new("rex")
        .args(["--timeout", "3s", METHOD, "-", "--json"])
        .env_remove("REX_BLOCK")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(RexError::Spawn)?;
    let written = child.stdin.take().expect("stdin is piped").write_all(code.as_bytes());
    let output = child.wait_with_output().map_err(RexError::Spawn)?;
    if !output.status.success() {
        return Err(RexError::api(METHOD, &String::from_utf8_lossy(&output.stderr)));
    }
    written.map_err(RexError::Spawn)?;
    serde_json::from_slice(&output.stdout).map_err(|source| RexError::Decode { method: METHOD, source })
}

/// The reply to `request` from `rex api call`.
#[instrument(level = "debug", name = "rex.call", skip_all, fields(method = M::NAME))]
fn call<M: Method>(request: &M) -> Result<M::Output> {
    let method = M::NAME;
    let args = serde_json::to_string(request).map_err(|source| RexError::Encode { method, source })?;
    trace!(%args, "rex api call");
    let output = Command::new("rex")
        .args(["--timeout", M::TIMEOUT, "api", "call", method, &args])
        .output()
        .map_err(RexError::Spawn)?;
    if !output.status.success() {
        return Err(RexError::api(method, &String::from_utf8_lossy(&output.stderr)));
    }
    serde_json::from_slice(&output.stdout).map_err(|source| RexError::Decode { method, source })
}
