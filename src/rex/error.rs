use std::io;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum RexError {
    #[error("failed to run `rex`; is it on PATH?")]
    Spawn(#[source] io::Error),
    #[error("failed to encode {method} arguments")]
    Encode { method: &'static str, source: serde_json::Error },
    #[error("unexpected output from rex {method}")]
    Decode { method: &'static str, source: serde_json::Error },
    /// The server, or `rex` itself, refused or failed the call.
    #[error("rex {method}: {message}")]
    Api { method: &'static str, message: String },
    #[error("no Rex app is connected")]
    NoApp,
    #[error("several Rex apps are connected; set REX_CLIENT to the one to use")]
    SeveralApps,
    #[error("no single Rex app matches REX_CLIENT={0}")]
    UnknownApp(String),
}

impl RexError {
    /// An [`RexError::Api`] from what `rex` printed to stderr: `Error: MESSAGE (status=N code=CODE)`.
    pub(super) fn api(method: &'static str, stderr: &str) -> Self {
        let text = stderr.trim();
        let text = text.strip_prefix("Error: ").unwrap_or(text);
        let message = text.rsplit_once(" (status=").map_or(text, |(message, _)| message);
        Self::Api { method, message: message.to_owned() }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::status_and_code(
        "Error: stream response \"control-1\" failed: session session:00 not found (status=404 code=session_not_found)\n",
        "stream response \"control-1\" failed: session session:00 not found"
    )]
    #[case::parenthesis_in_message(
        "Error: decoding args (x) for \"a\": bad (status=400 code=bad_request)",
        "decoding args (x) for \"a\": bad"
    )]
    #[case::no_status(
        "Error: dial unix /tmp/rex.sock: connect: no such file",
        "dial unix /tmp/rex.sock: connect: no such file"
    )]
    #[case::empty("", "")]
    fn stderr_becomes_the_message(#[case] stderr: &str, #[case] message: &str) {
        let error = RexError::api("session.view", stderr);

        assert_eq!(error.to_string(), format!("rex session.view: {message}"));
    }
}
