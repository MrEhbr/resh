//! The Rex control API methods resh calls; each input type names its method and output.

pub(crate) mod client;
pub(crate) mod hosts;
pub(crate) mod session;
pub(crate) mod target;
pub(crate) mod terminal;

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

/// The input of a control API method.
pub(crate) trait Method: Serialize {
    const NAME: &'static str;
    /// `rex --timeout` for the call.
    const TIMEOUT: &'static str = "3s";
    type Output: DeserializeOwned;
}

/// A Lua list in `rex do --json` output, where an empty one is `{}`.
fn lua_list<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Vec<T>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum LuaList<T> {
        List(Vec<T>),
        Empty(EmptyTable),
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct EmptyTable {}

    Ok(match LuaList::deserialize(deserializer)? {
        LuaList::List(items) => items,
        LuaList::Empty(EmptyTable {}) => Vec::new(),
    })
}

#[cfg(test)]
fn parse<T: DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap()
}
