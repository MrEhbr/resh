//! What resh keeps between runs, in `$XDG_STATE_HOME/resh/state.json`, by default
//! `~/.local/state/resh/state.json`.

use std::{cell::RefCell, fs, io, path::PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::rex::SessionId;

thread_local! {
    /// The state file; `None` keeps nothing, as in tests until [`set_dir`].
    static FILE: RefCell<Option<PathBuf>> = RefCell::new(state_file());
}

/// `resh/state.json` in the XDG state directory.
#[cfg(not(test))]
fn state_file() -> Option<PathBuf> {
    use etcetera::BaseStrategy;
    etcetera::choose_base_strategy().ok()?.state_dir().map(|dir| dir.join("resh/state.json"))
}

#[cfg(test)]
fn state_file() -> Option<PathBuf> {
    None
}

/// Keeps this thread's state in `dir` from now on.
#[cfg(test)]
pub(crate) fn set_dir(dir: PathBuf) {
    FILE.set(Some(dir.join("state.json")));
}

/// What resh keeps between runs; a field missing from the file is its default.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The session resh last switched away from.
    pub previous: Option<SessionId>,
}

impl State {
    /// The kept state; the default when nothing is kept yet.
    pub fn load() -> Result<Self> {
        let Some(file) = FILE.with_borrow(Clone::clone) else { return Ok(Self::default()) };
        match fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str(&text).with_context(|| format!("Failed to parse {}", file.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("Failed to read {}", file.display())),
        }
    }

    /// Loads the state, applies `change` and keeps the result, replacing the file in one rename.
    pub fn update(change: impl FnOnce(&mut Self)) -> Result<()> {
        let mut state = Self::load()?;
        change(&mut state);
        let Some(file) = FILE.with_borrow(Clone::clone) else { return Ok(()) };
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).with_context(|| format!("Failed to create {}", dir.display()))?;
        }
        let temp = file.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(&state)?)
            .with_context(|| format!("Failed to write {}", temp.display()))?;
        fs::rename(&temp, &file).with_context(|| format!("Failed to replace {}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_is_loaded_back() {
        let temp = tempfile::tempdir().unwrap();
        set_dir(temp.path().join("resh"));
        assert_eq!(State::load().unwrap(), State::default());

        State::update(|state| state.previous = Some(SessionId::new("session:1"))).unwrap();

        assert_eq!(State::load().unwrap().previous, Some(SessionId::new("session:1")));
    }

    #[test]
    fn fields_missing_from_the_file_take_their_default() {
        let temp = tempfile::tempdir().unwrap();
        set_dir(temp.path().to_path_buf());
        fs::write(temp.path().join("state.json"), "{}").unwrap();

        assert_eq!(State::load().unwrap(), State::default());
    }
}
