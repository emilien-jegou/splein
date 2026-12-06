// Responsibility: The PAM wire — the parent/child conversation protocol and result types.

use serde::{Deserialize, Serialize};

/// How a PAM conversation ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PamResult {
    Success,
    AuthFailed,
    MaxTries,
    StartFailed,
    #[default]
    PamError,
    /// The shell aborted (the child was killed or reported cancellation).
    Aborted,
}

/// One prompt or message from PAM, direction parent→shell renderer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PamMessage {
    pub message: String,
    /// Whether the response should be echoed (passwords are not).
    pub echo: bool,
    /// An error message, not a prompt.
    pub error: bool,
    /// Whether PAM waits for a response to this message.
    #[serde(default)]
    pub response_required: bool,
}

/// The parent→child reply to a prompt.
///
/// One field, because that is the whole of what a conversation function needs:
/// `conv` is handed the reply strings and nothing else. A `consumed` flag used to
/// ride along to mirror pam's `PAM_DISAUTHTOK` bookkeeping; the helper never read
/// it, and a wire field nobody reads is a second definition of the protocol.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PamResponse {
    pub response: String,
}

/// One event over the socketpair. Line-delimited JSON: every frame is one
/// serde_json line (CR-free), `AuthRequest` expects a `Response` back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PamEvent {
    Message(PamMessage),
    Response(PamResponse),
    Exit(PamResult),
}

pub(crate) fn write_event(
    stream: &mut impl std::io::Write,
    event: &PamEvent,
) -> std::io::Result<()> {
    let mut line = serde_json::to_string(event).expect("frame serializes");
    line.push('\n');
    // Flush unconditionally: the conversation is line-delimited lockstep, and
    // a buffered writer (BufWriter) would otherwise hold the frame until the
    // 8 KiB buffer fills — deadlocking both sides of the socketpair.
    stream.write_all(line.as_bytes())?;
    stream.flush()
}

pub(crate) fn read_event(stream: &mut impl std::io::BufRead) -> std::io::Result<PamEvent> {
    let mut line = String::new();
    let read = stream.read_line(&mut line)?; // riode-lint: allow(unbounded-read): roadmap/hardening.md — the frame codec gains MAX_FRAME
    if read == 0 {
        // EOF: the child died mid-conversation
        return Ok(PamEvent::Exit(PamResult::Aborted));
    }
    serde_json::from_str(&line)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn default_authentication_result_is_fail_closed() {
        assert_eq!(PamResult::default(), PamResult::PamError);
    }

    #[test]
    fn events_round_trip_through_a_socket_pair() {
        let (mut write_end, read_end) = unix_socket_pair();
        write_event(
            &mut write_end,
            &PamEvent::Message(PamMessage {
                message: "Password:".into(),
                echo: false,
                error: false,
                response_required: true,
            }),
        )
        .expect("write");
        write_event(&mut write_end, &PamEvent::Response(PamResponse::default()))
            .expect("write");
        let mut reader = BufReader::new(read_end);
        assert_eq!(
            read_event(&mut reader).expect("read"),
            PamEvent::Message(PamMessage {
                message: "Password:".into(),
                echo: false,
                error: false,
                response_required: true,
            })
        );
        assert_eq!(
            read_event(&mut reader).expect("read"),
            PamEvent::Response(PamResponse::default())
        );
    }

    #[test]
    fn events_round_trip_through_a_buffered_writer() {
        // Regression: the conversation heads write through BufWriters; a frame
        // must reach the peer without a drop or explicit flush by the caller.
        let (write_end, read_end) = unix_socket_pair();
        let mut buffered = std::io::BufWriter::new(write_end);
        write_event(&mut buffered, &PamEvent::Message(PamMessage::default()))
            .expect("write");
        let mut reader = BufReader::new(read_end);
        assert_eq!(read_event(&mut reader).expect("read"), PamEvent::Message(PamMessage::default()));
    }

    #[test]
    fn eof_maps_to_aborted() {
        let (write_end, read_end) = unix_socket_pair();
        drop(write_end);
        let mut reader = BufReader::new(read_end);
        assert_eq!(read_event(&mut reader).expect("read"), PamEvent::Exit(PamResult::Aborted));
    }

    fn unix_socket_pair() -> (std::os::unix::net::UnixStream, std::os::unix::net::UnixStream) {
        std::os::unix::net::UnixStream::pair().expect("socketpair")
    }
}
