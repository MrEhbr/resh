//! `client.*` methods.

use serde::{Deserialize, Serialize, de::IgnoredAny};

use super::Method;
use crate::rex::{
    RexError,
    ids::{ClientId, SessionId},
};

/// Rex apps only.
#[derive(Debug, Serialize)]
pub(crate) struct ListApps {
    kinds: [&'static str; 1],
}

impl ListApps {
    pub(crate) const ALL: Self = Self { kinds: ["app"] };
}

impl Method for ListApps {
    type Output = ClientList;

    const NAME: &'static str = "client.list";
}

#[derive(Debug, Deserialize)]
pub(crate) struct ClientList {
    #[serde(default)]
    clients: Vec<Client>,
}

impl ClientList {
    pub(crate) fn only_connected(self) -> Result<ClientId, RexError> {
        let mut connected = self.clients.into_iter().filter(|c| c.connection_state == ConnectionState::Connected);
        match (connected.next(), connected.next()) {
            (Some(client), None) => Ok(client.client_id),
            (None, _) => Err(RexError::NoApp),
            (Some(_), Some(_)) => Err(RexError::SeveralApps),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Client {
    client_id: ClientId,
    #[serde(default)]
    connection_state: ConnectionState,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConnectionState {
    Lost,
    #[default]
    #[serde(other)]
    Connected,
}

/// `client.perform` of the app's `session.select` action.
#[derive(Debug, Serialize)]
pub(crate) struct SelectSession<'a> {
    client_id: &'a ClientId,
    action: &'static str,
    args: SelectArgs<'a>,
}

impl<'a> SelectSession<'a> {
    pub(crate) fn new(client_id: &'a ClientId, session_id: &'a SessionId) -> Self {
        Self { client_id, action: "session.select", args: SelectArgs { session_id } }
    }
}

impl Method for SelectSession<'_> {
    type Output = IgnoredAny;

    const NAME: &'static str = "client.perform";
    /// Longer than the 10s the server waits for the app.
    const TIMEOUT: &'static str = "12s";
}

#[derive(Debug, Serialize)]
struct SelectArgs<'a> {
    session_id: &'a SessionId,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::{Value, json};

    use super::*;
    use crate::rex::api::parse;

    #[rstest]
    #[case::lost_app_skipped(json!([{"client_id": "c1", "connection_state": "lost"}, {"client_id": "c2"}]), Ok("c2"))]
    #[case::unknown_state_counts_as_connected(json!([{"client_id": "c1", "connection_state": "napping"}]), Ok("c1"))]
    #[case::no_app(json!([]), Err("no Rex app is connected"))]
    #[case::several_apps(
        json!([{"client_id": "c1"}, {"client_id": "c2"}]),
        Err("several Rex apps are connected; set REX_CLIENT to the one to use")
    )]
    fn only_the_single_connected_app_is_chosen(#[case] clients: Value, #[case] expected: Result<&str, &str>) {
        let chosen = parse::<ClientList>(json!({"clients": clients})).only_connected();

        assert_eq!(chosen.map_err(|e| e.to_string()), expected.map(|id| parse(json!(id))).map_err(str::to_owned));
    }

    #[test]
    fn select_input_has_the_documented_shape() {
        let (client, session) = (parse(json!("c1")), parse(json!("s1")));

        assert_eq!(
            serde_json::to_value(SelectSession::new(&client, &session)).unwrap(),
            json!({"client_id": "c1", "action": "session.select", "args": {"session_id": "s1"}})
        );
    }
}
