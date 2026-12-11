//! [`config`] is the config file; [`session`] finds the sessions resh can go to and opens them;
//! [`preview`] gathers what a session shows; [`rex`] calls the Rex control API; [`zoxide`] reads
//! the directories zoxide ranks; [`cli`] and [`tui`] drive them; [`ext`] extends std types;
//! [`logging`] sets up tracing; [`state`] keeps what resh needs between runs.

pub mod cli;
pub mod config;
pub mod ext;
pub mod logging;
pub mod preview;
pub mod rex;
pub mod session;
pub mod state;
pub mod tui;
pub mod zoxide;
