// Responsibility: A completed response, typed for the caller.

use serde::de::DeserializeOwned;

use crate::error::{NetError, NetResult};
use crate::url::Url;
use crate::wire::WireResponse;

/// A response a caller reads.
///
/// A non-2xx status is *not* an error by default: `status()` and the body are
/// there for a 404 the caller wants to interpret, and `error_for_status()` is
/// the opt-in. That is what lets the retry policy live in one place (`query`)
/// instead of being guessed from an error string in the transport.
#[derive(Clone, Debug)]
pub struct Response {
    wire: WireResponse,
}

impl Response {
    /// Wraps a received response.
    pub fn new(wire: WireResponse) -> Self {
        Self { wire }
    }

    /// The status code.
    pub fn status(&self) -> u16 {
        self.wire.status
    }

    /// Whether the status is 2xx.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.wire.status)
    }

    /// One header, case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.wire.header(name)
    }

    /// The URL that produced it, after resolution.
    pub fn url(&self) -> &Url {
        &self.wire.url
    }

    /// The raw body.
    pub fn bytes(&self) -> &[u8] {
        &self.wire.body
    }

    /// The body as text, lossy on invalid UTF-8.
    ///
    /// Lossy rather than failing: a shell showing a server's HTML error page
    /// should show *some* of it, not refuse the response.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.wire.body).into_owned()
    }

    /// The body decoded as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> NetResult<T> {
        serde_json::from_slice(&self.wire.body).map_err(|error| NetError::Decode(error.to_string()))
    }

    /// Turns a 4xx/5xx into [`NetError::Http`], keeping the body when it is text.
    pub fn error_for_status(self) -> NetResult<Self> {
        if self.is_success() {
            return Ok(self);
        }
        Err(NetError::Http {
            status: self.wire.status,
            body: Some(self.text()),
        })
    }
}
