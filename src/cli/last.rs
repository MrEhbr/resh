use anyhow::{Context, Result};
use tracing::instrument;

use crate::{session::Sessions, state::State};

/// Switches to the session resh last switched away from, keeping the one left as the previous one.
#[instrument(name = "cmd.last", skip_all)]
pub fn run() -> Result<()> {
    let session = State::load()?.previous.context("No previous session")?;
    Sessions::switch(&session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        rex::{self, SessionId, fake::FakeRex},
        state,
    };

    #[test]
    fn last_switches_back_and_keeps_the_session_left() {
        let temp = tempfile::tempdir().unwrap();
        state::set_dir(temp.path().to_path_buf());
        State::update(|state| state.previous = Some(SessionId::new("s2"))).unwrap();
        let rex = rex::set_client(FakeRex::running(&["a", "b"]).inside("s1"));

        run().unwrap();

        assert_eq!(rex.selected().as_deref(), Some("b"));
        assert_eq!(State::load().unwrap().previous, Some(SessionId::new("s1")));
    }

    #[test]
    fn last_fails_before_any_switch() {
        let temp = tempfile::tempdir().unwrap();
        state::set_dir(temp.path().to_path_buf());

        assert_eq!(run().unwrap_err().to_string(), "No previous session");
    }
}
