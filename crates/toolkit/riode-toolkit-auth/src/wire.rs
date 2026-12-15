// Responsibility: The PAM wire — the parent/child conversation protocol and result types.

use serde::{Deserialize, Serialize};

use riode_toolkit_common::{read_record, ReadError, ReadLimits};

use crate::secret::Secret;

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
    ///
    /// No `serde(default)`: a frame that omits it would read as "no response needed", and the
    /// conversation would wait forever for a reply nobody was asked for. The parent always writes
    /// it, so a frame without it is a protocol this side does not understand.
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
    /// The answer, as a [`Secret`]: NUL-free by construction, so the helper's FFI call has no
    /// fallback to take, and redacted in `Debug`.
    pub response: Secret,
}

/// One event over the socketpair. Line-delimited JSON: every frame is one
/// serde_json line (CR-free), `AuthRequest` expects a `Response` back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PamEvent {
    Message(PamMessage),
    Response(PamResponse),
    Exit(PamResult),
}

/// What one frame may cost.
///
/// A frame is one JSON line and this protocol's own events are a few hundred
/// bytes, so this is orders of magnitude of slack — and it is the difference
/// between `read_line`, which grows with whatever a peer sends, and a reader that
/// ends the conversation instead.
const FRAME_LIMITS: ReadLimits = ReadLimits {
    max_record: 64 * 1024,
    max_total: 64 * 1024,
    max_records: 1,
};

/// The line-delimited JSON codec over one end of the socketpair.
///
/// The bound lives here rather than at each call site: these two methods are the
/// only way bytes become an event, so no conversation can forget it.
pub(crate) struct Frames<S> {
    stream: S,
}

impl<S> Frames<S> {
    /// Wraps one end of the conversation.
    pub(crate) fn new(stream: S) -> Self {
        Self { stream }
    }
}

impl<S: std::io::Write> Frames<S> {
    /// Writes one frame.
    pub(crate) fn write(&mut self, event: &PamEvent) -> std::io::Result<()> {
        let mut line = serde_json::to_string(event).expect("frame serializes");
        line.push('\n');
        // Flush unconditionally: the conversation is line-delimited lockstep, and
        // a buffered writer (BufWriter) would otherwise hold the frame until the
        // 8 KiB buffer fills — deadlocking both sides of the socketpair.
        self.stream.write_all(line.as_bytes())?;
        self.stream.flush()
    }
}

impl<S: std::io::BufRead> Frames<S> {
    /// Reads one frame, or reports that the peer went away.
    ///
    /// A clean EOF is the child dying mid-conversation, which is a result and
    /// not an error: the shell shows it as aborted. A frame past the cap is an
    /// error, because there is no half a frame to answer.
    pub(crate) fn read(&mut self) -> std::io::Result<PamEvent> {
        match read_record(&mut self.stream, FRAME_LIMITS) {
            Ok(record) => serde_json::from_str(record.as_str())
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error)),
            Err(ReadError::Io(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                Ok(PamEvent::Exit(PamResult::Aborted))
            }
            Err(ReadError::Io(error)) => Err(error),
            Err(other) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                other.to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    /// The gate for D10: an omission this side cannot interpret is a bad frame, not a guess.
    #[test]
    fn a_message_without_response_required_is_refused() {
        let decoded: Result<PamMessage, _> =
            serde_json::from_str(r#"{"message":"Password:","echo":false,"error":false}"#);
        assert!(
            decoded.is_err(),
            "a missing `response_required` is not a silent false"
        );
        let complete: PamMessage = serde_json::from_str(
            r#"{"message":"Password:","echo":false,"error":false,"response_required":true}"#,
        )
        .expect("the whole shape decodes");
        assert!(complete.response_required);
    }

    #[test]
    fn default_authentication_result_is_fail_closed() {
        assert_eq!(PamResult::default(), PamResult::PamError);
    }

    #[test]
    fn events_round_trip_through_a_socket_pair() {
        let (mut write_end, read_end) = unix_socket_pair();
        Frames::new(&mut write_end)
            .write(&PamEvent::Message(PamMessage {
                message: "Password:".into(),
                echo: false,
                error: false,
                response_required: true,
            }))
            .expect("write");
        Frames::new(&mut write_end)
            .write(&PamEvent::Response(PamResponse::default()))
            .expect("write");
        let mut reader = BufReader::new(read_end);
        assert_eq!(
            Frames::new(&mut reader).read().expect("read"),
            PamEvent::Message(PamMessage {
                message: "Password:".into(),
                echo: false,
                error: false,
                response_required: true,
            })
        );
        assert_eq!(
            Frames::new(&mut reader).read().expect("read"),
            PamEvent::Response(PamResponse::default())
        );
    }

    #[test]
    fn events_round_trip_through_a_buffered_writer() {
        // Regression: the conversation heads write through BufWriters; a frame
        // must reach the peer without a drop or explicit flush by the caller.
        let (write_end, read_end) = unix_socket_pair();
        let mut buffered = std::io::BufWriter::new(write_end);
        Frames::new(&mut buffered)
            .write(&PamEvent::Message(PamMessage::default()))
            .expect("write");
        let mut reader = BufReader::new(read_end);
        assert_eq!(
            Frames::new(&mut reader).read().expect("read"),
            PamEvent::Message(PamMessage::default())
        );
    }

    #[test]
    fn a_frame_past_the_cap_is_an_error_not_a_growth() {
        // A peer picks the content of a frame, never how much this side allocates
        // for it: an unterminated frame is refused rather than read to the end.
        // A cursor and not a socketpair: what is under test is the reader's
        // bound, and a peer filling a socket buffer would only add a reason for
        // the test to block (writing 70 KiB before the read does exactly that).
        let mut peer = std::io::Cursor::new(vec![b'x'; 70_000]);
        let error = Frames::new(&mut peer).read().expect_err("over the cap");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn eof_maps_to_aborted() {
        let (write_end, read_end) = unix_socket_pair();
        drop(write_end);
        let mut reader = BufReader::new(read_end);
        assert_eq!(
            Frames::new(&mut reader).read().expect("read"),
            PamEvent::Exit(PamResult::Aborted)
        );
    }

    fn unix_socket_pair() -> (
        std::os::unix::net::UnixStream,
        std::os::unix::net::UnixStream,
    ) {
        std::os::unix::net::UnixStream::pair().expect("socketpair")
    }
}
