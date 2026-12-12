// Responsibility: The transport's error vocabulary and its flattening into HookError.

use riode_toolkit_common::HookError;

/// Where a timeout happened. Two requests can time out at different points and
/// need different fixes, so the phase is carried rather than guessed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Turning the host into addresses. Named separately from [`Phase::Connect`]
    /// because it is the step a connect deadline cannot interrupt, so when it
    /// eats the budget the reader should look at name resolution, not at the socket.
    Resolve,
    /// Establishing the TCP connection.
    Connect,
    /// Sending the request (head or body) to the server.
    Write,
    /// Waiting for the response head.
    Headers,
    /// Reading the body.
    Body,
    /// The whole exchange, from resolution to the last body byte.
    ///
    /// Named apart from the per-read deadlines because it answers a different question: a server
    /// that sends one byte just inside [`Limits::read`](crate::Limits::read), forever, never trips
    /// any single deadline and still holds a pooled connection open indefinitely. When this phase
    /// expires the peer was slow in aggregate, and the fix is the size of the budget rather than
    /// the slack of one read.
    Exchange,
}

/// Everything the transport can fail at.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NetError {
    /// A deadline expired. `phase` says which one.
    #[error("timed out during {phase:?}")]
    Timeout {
        /// Which deadline expired.
        phase: Phase,
    },
    /// The host did not resolve.
    #[error("dns: {0}")]
    Dns(String),
    /// The connection failed.
    #[error("connect: {0}")]
    Connect(String),
    /// The URL did not parse, or the scheme has no backend.
    #[error("url: {0}")]
    Url(String),
    /// The response head was malformed.
    #[error("protocol: {0}")]
    Protocol(String),
    /// An HTTP status the caller asked to treat as an error.
    #[error("http {status}")]
    Http {
        /// The status code.
        status: u16,
        /// The response body, when it was text.
        body: Option<String>,
    },
    /// A header name or value that the grammar does not admit.
    #[error("header: {0}")]
    Header(String),
    /// The peer stopped sending before the framing said it would.
    #[error("truncated body: {received} of {expected} announced bytes")]
    Truncated {
        /// What the framing announced.
        expected: u64,
        /// What actually arrived.
        received: u64,
    },
    /// A body exceeded the cap the client allows.
    #[error("body too large: {limit} bytes")]
    BodyTooLarge {
        /// The cap that was hit.
        limit: u64,
    },
    /// A payload did not decode.
    #[error("decode: {0}")]
    Decode(String),
    /// The work was abandoned.
    #[error("cancelled")]
    Cancelled,
}

impl From<crate::middleware::MiddlewareError> for NetError {
    fn from(error: crate::middleware::MiddlewareError) -> Self {
        use crate::middleware::MiddlewareError;
        match error {
            MiddlewareError::Net(net) => net,
            // The exchange loop asks the cancellation token before each attempt, and that token's
            // only answer is the cancellation itself — so this is not a lossy mapping.
            MiddlewareError::Hook(_) => Self::Cancelled,
        }
    }
}

impl From<NetError> for HookError {
    fn from(error: NetError) -> Self {
        match error {
            NetError::Cancelled => HookError::Cancelled,
            NetError::Timeout { .. } => HookError::Timeout,
            other => HookError::Backend(other.to_string()),
        }
    }
}

/// The transport's result alias.
pub type NetResult<T> = Result<T, NetError>;
