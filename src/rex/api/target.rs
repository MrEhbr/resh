//! `target.*` methods.

use serde::{Deserialize, Serialize};

use super::Method;
use crate::rex::ids::{ClientId, SessionId};

/// One query for one kind of target.
#[derive(Debug, Serialize)]
pub(crate) struct Resolve<'a> {
    kinds: [TargetKind; 1],
    queries: [&'a str; 1],
}

impl<'a> Resolve<'a> {
    pub(crate) fn new(kind: TargetKind, query: &'a str) -> Self {
        Self { kinds: [kind], queries: [query] }
    }
}

impl Method for Resolve<'_> {
    type Output = Resolved;

    const NAME: &'static str = "target.resolve";
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TargetKind {
    Session,
    Client,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Resolved {
    results: Vec<Resolution>,
}

impl Resolved {
    pub(crate) fn session_id(self) -> Option<SessionId> {
        self.target()?.session_id
    }

    pub(crate) fn client_id(self) -> Option<ClientId> {
        self.target()?.client_id
    }

    /// The target of the only query, when it matched exactly one thing.
    fn target(self) -> Option<Target> {
        self.results.into_iter().next().filter(|r| r.status == Status::Resolved)?.target
    }
}

#[derive(Debug, Deserialize)]
struct Resolution {
    status: Status,
    target: Option<Target>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Resolved,
    #[serde(other)]
    Unmatched,
}

#[derive(Debug, Deserialize)]
struct Target {
    session_id: Option<SessionId>,
    client_id: Option<ClientId>,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use serde_json::{Value, json};

    use super::*;
    use crate::rex::api::parse;

    #[rstest]
    #[case::resolved(json!([{"status": "resolved", "target": {"session_id": "s1"}}]), Some("s1"))]
    #[case::not_found(json!([{"status": "not_found"}]), None)]
    #[case::ambiguous(json!([{"status": "ambiguous", "target": {"session_id": "s1"}}]), None)]
    fn only_a_single_match_resolves(#[case] results: Value, #[case] expected: Option<&str>) {
        let resolved: Resolved = parse(json!({"results": results}));

        assert_eq!(resolved.session_id(), expected.map(|id| parse(json!(id))));
    }

    #[test]
    fn resolve_input_has_the_documented_shape() {
        assert_eq!(
            serde_json::to_value(Resolve::new(TargetKind::Client, "studio")).unwrap(),
            json!({"kinds": ["client"], "queries": ["studio"]})
        );
    }
}
