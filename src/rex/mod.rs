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
    sync::mpsc::{self, Receiver},
    thread,
};

use serde::de::DeserializeOwned;
use tracing::{info, instrument, trace, warn};

use self::{
    api::{
        Method,
        client::{ListApps, SelectSession},
        hosts::{HostList, ListHosts},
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
    ids::{BlockId, Host, SessionId},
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

/// [`Rex::remote_sessions`] of this thread's client.
pub fn remote_sessions() -> Receiver<Vec<RexSession>> {
    client().remote_sessions()
}

/// [`Rex::current_session`] of this thread's client.
pub fn current_session() -> Option<SessionId> {
    client().current_session()
}

/// [`Rex::find`] of this thread's client.
pub fn find(host: &Host, label: &str) -> Result<Option<SessionId>> {
    client().find(host, label)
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
    /// This machine's sessions with the states their programs reported.
    fn sessions(&self) -> Result<Vec<RexSession>>;

    /// The sessions of each host in the server's host list, as [`Rex::sessions`], sent as each host
    /// answers; a host that fails is skipped, and the channel closes once every host is done.
    fn remote_sessions(&self) -> Receiver<Vec<RexSession>>;

    /// The session holding this process's pane, when running inside Rex.
    fn current_session(&self) -> Option<SessionId>;

    /// The session labeled `label` on `host`'s server.
    fn find(&self, host: &Host, label: &str) -> Result<Option<SessionId>>;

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

/// [`Rex`] through the `rex` command on `PATH`, reaching a host's server with `rex -S`; switching
/// needs Remote Control enabled in the app.
#[derive(Debug, Clone, Copy, Default)]
pub struct RexCli;

impl Rex for RexCli {
    fn sessions(&self) -> Result<Vec<RexSession>> {
        sessions_on(None)
    }

    /// Lists the host list, then each host, on threads of their own.
    fn remote_sessions(&self) -> Receiver<Vec<RexSession>> {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let hosts = call(None, &ListHosts {}).map(HostList::labels).unwrap_or_else(|error| {
                warn!(%error, "hosts unknown");
                Vec::new()
            });
            for host in hosts {
                let sender = sender.clone();
                thread::spawn(move || match sessions_on(Some(&host)) {
                    Ok(listed) => drop(sender.send(listed)),
                    Err(error) => warn!(%error, %host, "host's sessions not listed"),
                });
            }
        });
        receiver
    }

    fn current_session(&self) -> Option<SessionId> {
        let block = std::env::var("REX_BLOCK").ok()?;
        match call(None, &Resolve::new(TargetKind::Session, &block)) {
            Ok(resolved) => resolved.session_id(),
            Err(error) => {
                warn!(%error, block, "current session unknown");
                None
            },
        }
    }

    fn find(&self, host: &Host, label: &str) -> Result<Option<SessionId>> {
        let resolved = call(Some(host), &Resolve::new(TargetKind::Session, label))?;
        Ok(resolved.session_id().map(|id| id.on(Some(host.clone()))))
    }

    fn create(&self, plan: &NewSession) -> Result<SessionId> {
        let host = plan.host.as_ref();
        let created = call(host, &CreateSession::from(plan))?;
        info!(name = %plan.name, id = %created.session_id, host = host.map(Host::as_str), tabs = plan.windows.len() + 1, "session created");

        if let [main, _, ..] = created.initial_windows.as_slice()
            && let Err(error) = call(host, &FocusWindow { session_id: &created.session_id, window_id: &main.window_id })
        {
            warn!(%error, "first tab not focused");
        }
        Ok(created.session_id.on(plan.host.clone()))
    }

    fn capture(&self, session: &SessionId, block: Option<&BlockId>) -> Result<Option<String>> {
        let host = session.host();
        let view;
        let block = match block {
            Some(block) => block,
            None => {
                view = call(host, &ViewSession { session_id: session })?;
                let Some(block) = view.focused_block() else { return Ok(None) };
                block
            },
        };
        let screen = call(host, &InBlock { session_id: session, block_id: block, args: FormatVt::PART })?;
        let Some(mut read) = screen.tail() else { return Ok(Some(screen.content)) };
        let mut text = if read.offset == screen.content.len() as u64 { screen.content } else { String::new() };
        loop {
            let part = call(host, &InBlock { session_id: session, block_id: block, args: &read })?;
            text.push_str(&part.data);
            if part.eof || part.data.is_empty() {
                return Ok(Some(text));
            }
            read.offset += part.data.len() as u64;
        }
    }

    fn kill(&self, session: &SessionId) -> Result<()> {
        call(session.host(), &DestroySession { session_id: session }).map(drop)
    }

    /// Asks the app through the session's server, the only one that knows the session.
    fn select(&self, session: &SessionId) -> Result<()> {
        let host = session.host();
        call(host, &SelectSession::new(&app(host)?, session)).map(drop)
    }
}

/// The sessions of `host`'s server, else this machine's, all in one `rex do` with a 1s, else 3s,
/// `rex --timeout`.
fn sessions_on(host: Option<&Host>) -> Result<Vec<RexSession>> {
    let timeout = if host.is_some() { "1s" } else { "3s" };
    let listed = script::<SessionList>(host, timeout, include_str!("sessions.lua"))?.sessions;
    Ok(listed.into_iter().map(|s| RexSession { session_id: s.session_id.on(host.cloned()), ..s }).collect())
}

/// The Rex app connected to `host`'s server, else this machine's, that `REX_CLIENT` names, else the
/// only one connected.
fn app(host: Option<&Host>) -> Result<ClientId> {
    match std::env::var("REX_CLIENT") {
        Ok(name) => call(host, &Resolve::new(TargetKind::Client, &name))?.client_id().ok_or(RexError::UnknownApp(name)),
        Err(_) => call(host, &ListApps::ALL)?.only_connected(),
    }
}

/// `rex` with `--timeout`, reaching `host`'s server when given.
fn rex(host: Option<&Host>, timeout: &str) -> Command {
    let mut rex = Command::new("rex");
    rex.args(["--timeout", timeout]);
    if let Some(host) = host {
        rex.args(["-S", host.as_str()]);
    }
    rex
}

/// What the Lua `code` returns, from `rex do` reading it on stdin with no default target block.
#[instrument(level = "debug", name = "rex.do", skip_all, fields(host = host.map(Host::as_str)))]
fn script<T: DeserializeOwned>(host: Option<&Host>, timeout: &str, code: &str) -> Result<T> {
    const METHOD: &str = "do";
    let mut child = rex(host, timeout)
        .args([METHOD, "-", "--json"])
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

/// The reply to `request` from `rex api call` on `host`'s server, else this machine's.
#[instrument(level = "debug", name = "rex.call", skip_all, fields(method = M::NAME, host = host.map(Host::as_str)))]
fn call<M: Method>(host: Option<&Host>, request: &M) -> Result<M::Output> {
    let method = M::NAME;
    let args = serde_json::to_string(request).map_err(|source| RexError::Encode { method, source })?;
    trace!(%args, "rex api call");
    let output = rex(host, M::TIMEOUT).args(["api", "call", method, &args]).output().map_err(RexError::Spawn)?;
    if !output.status.success() {
        return Err(RexError::api(method, &String::from_utf8_lossy(&output.stderr)));
    }
    serde_json::from_slice(&output.stdout).map_err(|source| RexError::Decode { method, source })
}
