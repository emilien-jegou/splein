// Responsibility: The request and response as they cross a transport boundary.

use crate::url::Url;

/// The HTTP methods a shell actually uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Read.
    Get,
    /// Create.
    Post,
    /// Replace.
    Put,
    /// Update in place.
    Patch,
    /// Remove.
    Delete,
    /// Headers only.
    Head,
}

impl Method {
    /// The request-line spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Head => "HEAD",
        }
    }

    /// Whether the method carries a body.
    pub fn has_body(self) -> bool {
        matches!(self, Method::Post | Method::Put | Method::Patch)
    }
}

/// One request, fully resolved — what a transport sees.
///
/// The builder produces this before any IO, so a middleware chain transforms a
/// value rather than mutating shared state mid-flight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireRequest {
    /// Method.
    pub method: Method,
    /// Absolute URL.
    pub url: Url,
    /// Headers in send order.
    pub headers: Vec<(String, String)>,
    /// Body bytes, when the method carries one.
    pub body: Option<Vec<u8>>,
}

impl WireRequest {
    /// Whether a header with this (case-insensitive) name is present.
    pub fn has_header(&self, name: &str) -> bool {
        let wanted = name.to_ascii_lowercase();
        self.headers
            .iter()
            .any(|(key, _)| key.to_ascii_lowercase() == wanted)
    }

    /// Replaces (or appends) a header.
    pub fn set_header(&mut self, name: &str, value: &str) {
        let wanted = name.to_ascii_lowercase();
        if let Some((_, existing)) = self
            .headers
            .iter_mut()
            .find(|(key, _)| key.to_ascii_lowercase() == wanted)
        {
            *existing = value.to_string();
            return;
        }
        self.headers.push((name.to_string(), value.to_string()));
    }
}

/// One response, as the transport received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireResponse {
    /// Status code.
    pub status: u16,
    /// Headers, lowercase names, in arrival order.
    pub headers: Vec<(String, String)>,
    /// Body bytes after any transfer decoding.
    pub body: Vec<u8>,
    /// The URL that was actually requested (after resolution).
    pub url: Url,
}

impl WireResponse {
    /// The first value of a (case-insensitive) header.
    pub fn header(&self, name: &str) -> Option<&str> {
        let wanted = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| *key == wanted)
            .map(|(_, value)| value.as_str())
    }
}
