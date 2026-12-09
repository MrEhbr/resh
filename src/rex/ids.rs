use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A label from the server's host list, given to `rex -S`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Host(String);

/// A session's ID on the server that assigned it: this machine's, or `host`'s; serialized as the
/// bare ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId {
    id: String,
    host: Option<Host>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct WindowId(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct BlockId(String);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct ClientId(String);

impl Host {
    /// ```
    /// # use resh::rex::Host;
    /// assert_eq!(Host::new("devbox").to_string(), "devbox");
    /// ```
    pub fn new(label: impl Into<String>) -> Self {
        Self(label.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `label` as `label@host`.
    ///
    /// ```
    /// # use resh::rex::Host;
    /// assert_eq!(Host::new("devbox").qualify("api"), "api@devbox");
    /// ```
    pub fn qualify(&self, label: &str) -> String {
        format!("{label}@{self}")
    }
}

impl SessionId {
    /// An ID on this machine's server.
    ///
    /// ```
    /// # use resh::rex::SessionId;
    /// assert_eq!(SessionId::new("session:1").to_string(), "session:1");
    /// ```
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into(), host: None }
    }

    /// The host whose server assigned it; `None` for this machine's.
    pub fn host(&self) -> Option<&Host> {
        self.host.as_ref()
    }

    /// The same ID, assigned by `host`'s server.
    pub(crate) fn on(self, host: Option<Host>) -> Self {
        Self { host, ..self }
    }
}

impl Serialize for SessionId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.id)
    }
}

impl<'de> Deserialize<'de> for SessionId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}

#[cfg(test)]
impl BlockId {
    pub(crate) fn new(id: &str) -> Self {
        Self(id.into())
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)
    }
}

impl fmt::Display for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
