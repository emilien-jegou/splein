// Responsibility: The greetd client — the unix-socket JSON IPC of a greeter session.

use riode_toolkit_common::{read_record, ReadLimits};
use serde::{Deserialize, Deserializer, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// The greetd socket path (also exported via `GREETD_SOCK`).
pub const DEFAULT_SOCKET: &str = "/run/greetd/greetd.sock";

/// One request to greetd (serde-tagged, lowercased per the greetd IPC).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GreetdRequest {
    CreateSession {
        username: String,
    },
    /// The answer to greetd's auth message (empty for non-secret messages).
    PostAuthMessageResponse {
        response: String,
    },
    /// Starts the session once authenticated. `cmd` defaults to the user's shell.
    StartSession {
        cmd: Vec<String>,
    },
    CancelSession,
}

/// One reply from greetd.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GreetdResponse {
    /// Both "authenticated, start the session now" and "session started" —
    /// greetd uses the same wire type for both.
    Success,
    /// An auth message to show, awaiting a response.
    ///
    /// The type and the error flag carry no `serde(default)`: a greetd that omits them is a
    /// protocol the client does not understand, and guessing "a visible prompt, no error" is the
    /// guess that puts a password on screen.
    AuthMessage {
        #[serde(default)]
        auth_message: String,
        auth_message_type: GreetdMessageType,
        #[serde(rename = "auth_message_error")]
        auth_message_error: bool,
    },
    Error {
        #[serde(default)]
        error_type: String,
        #[serde(default)]
        description: String,
    },
}

/// What kind of message greetd is showing.
///
/// A closed set, read fail-closed. `auth_message_type` is a free string on the wire, so before this
/// an unrecognized value decoded as "not secret" — which is a password prompt rendered with echo on.
/// An unknown type is [`Unknown`](Self::Unknown), and an unknown prompt is never echoed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GreetdMessageType {
    /// A password or another secret: never echo it.
    Secret,
    /// A plain question, echoed back.
    Visible,
    /// Informational only — no response is expected.
    Info,
    /// A type this client does not know, treated as a secret.
    #[default]
    Unknown,
}

impl GreetdMessageType {
    /// Whether a reply to this message would be a secret, so it is never echoed.
    #[must_use]
    pub fn is_secret(self) -> bool {
        !matches!(self, Self::Visible | Self::Info)
    }
}

impl From<String> for GreetdMessageType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "secret" => Self::Secret,
            "visible" => Self::Visible,
            "info" => Self::Info,
            _ => Self::Unknown,
        }
    }
}

impl<'de> Deserialize<'de> for GreetdMessageType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from(String::deserialize(deserializer)?))
    }
}

/// One greetd conversation step.
#[derive(Clone, Debug, PartialEq)]
pub enum GreetdStep {
    /// Show the message; respond via [`GreetdRequest::PostAuthMessageResponse`].
    Message {
        message: String,
        /// "secret" = a password (no echo); "visible" = a plain question; "info".
        secret: bool,
        error: bool,
    },
    /// Authenticated — start the session with a command.
    Authenticated,
    /// greetd refused (auth error, protocol error).
    Failed(String),
}

/// One request/response exchange over the socket.
pub fn exchange(
    stream: &mut UnixStream,
    request: &GreetdRequest,
) -> std::io::Result<GreetdResponse> {
    let line = serde_json::to_string(request).expect("request serializes") + "\n";
    stream.write_all(line.as_bytes())?;
    let mut reader = BufReader::new(stream.try_clone()?);
    read_response(&mut reader)
}

/// The most one greetd frame may cost — a session's JSON, generously.
const FRAME_LIMITS: ReadLimits = ReadLimits {
    max_record: 64 * 1024,
    max_total: 64 * 1024,
    max_records: 1,
};

/// Reads one line-delimited JSON response from a buffered reader.
///
/// Through [`read_record`], so a peer that never sends a newline is a closed
/// connection rather than a growing buffer; EOF stays an error, because a closed
/// greetd socket is not a refusal and must not be read as one.
pub fn read_response(reader: &mut impl BufRead) -> std::io::Result<GreetdResponse> {
    let record = read_record(reader, FRAME_LIMITS).map_err(|error| match error {
        riode_toolkit_common::ReadError::Io(io) => io,
        other => std::io::Error::new(std::io::ErrorKind::InvalidData, other.to_string()),
    })?;
    serde_json::from_str(record.as_str())
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

/// Walks one full auth conversation against the socket: CreateSession, then
/// PostAuthMessageResponse per message, then StartSession. `answers` yields
/// one response per auth message (secret or not).
#[bon::builder]
pub fn run_auth(
    socket: &str,
    username: &str,
    cmd: &[String],
    mut answers: impl FnMut(bool) -> Option<String>,
    timeout: Duration,
) -> GreetdStep {
    let Ok(mut stream) = connect(socket, timeout) else {
        return GreetdStep::Failed("greetd socket unreachable".into());
    };
    let Ok(response) = exchange(
        &mut stream,
        &GreetdRequest::CreateSession {
            username: username.to_string(),
        },
    ) else {
        return GreetdStep::Failed("greetd protocol error".into());
    };
    let mut current = response;
    loop {
        match current {
            // greetd's "success" after the auth flow: start the session
            GreetdResponse::Success => {
                return match exchange(
                    &mut stream,
                    &GreetdRequest::StartSession { cmd: cmd.to_vec() },
                ) {
                    Ok(GreetdResponse::Success) => GreetdStep::Authenticated,
                    Ok(GreetdResponse::Error { description, .. }) => {
                        GreetdStep::Failed(description)
                    }
                    Ok(_) => GreetdStep::Failed("unexpected reply".into()),
                    Err(error) => GreetdStep::Failed(error.to_string()),
                };
            }
            GreetdResponse::AuthMessage {
                auth_message,
                auth_message_type,
                auth_message_error,
            } => {
                let secret = auth_message_type.is_secret();
                if auth_message_error {
                    return GreetdStep::Message {
                        message: auth_message,
                        secret,
                        error: true,
                    };
                }
                let Some(answer) = answers(secret) else {
                    exchange(&mut stream, &GreetdRequest::CancelSession).ok(); // best-effort
                    return GreetdStep::Failed("cancelled".into());
                };
                match exchange(
                    &mut stream,
                    &GreetdRequest::PostAuthMessageResponse { response: answer },
                ) {
                    Ok(next) => current = next,
                    Err(error) => return GreetdStep::Failed(error.to_string()),
                }
            }
            GreetdResponse::Error { description, .. } => return GreetdStep::Failed(description),
        }
    }
}

fn connect(socket: &str, timeout: Duration) -> std::io::Result<UnixStream> {
    let stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    Ok(stream)
}

#[cfg(test)]
mod tests;
