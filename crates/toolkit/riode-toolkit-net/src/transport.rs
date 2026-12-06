// Responsibility: The std/TCP HTTP/1.1 exchange behind the Transport trait.

use std::io::{Cursor, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use riode_toolkit_common::Cancel;

use crate::body::{decode, Framing};
use crate::error::{NetError, NetResult, Phase};
use crate::parse;
use crate::wire::{WireRequest, WireResponse};

/// The limits one exchange runs under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How long a TCP connect may take.
    pub connect: Duration,
    /// How long a single read may block (headers and each body chunk).
    pub read: Duration,
    /// The largest body worth buffering. A shell is not a browser.
    pub max_body: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(5),
            read: Duration::from_secs(30),
            max_body: 8 * 1024 * 1024,
        }
    }
}

/// Where a request actually goes.
///
/// One method, because everything above it (cache, retry, policy) must not know
/// which transport is under it — that is what keeps `riode-toolkit-query`
/// transport-agnostic.
pub trait Transport: Send + Sync + 'static {
    /// Performs one exchange. Blocking, by contract.
    fn exchange(
        &self,
        request: &WireRequest,
        cancel: &Cancel,
        limits: Limits,
    ) -> NetResult<WireResponse>;
}

/// HTTP/1.1 over `std::net::TcpStream`, one connection per request.
///
/// Deliberately the smallest implementation that is honest: no keep-alive, no
/// HTTP/2, and no TLS. `https` reports that a TLS backend is not configured
/// rather than pretending to connect — the backend choice is an open decision,
/// and guessing it here would hard-code it for every caller.
pub struct TcpTransport;

impl Transport for TcpTransport {
    #[tracing::instrument(
        skip_all,
        fields(method = request.method.as_str(), host = %request.url.host, path = %request.url.path)
    )]
    fn exchange(
        &self,
        request: &WireRequest,
        cancel: &Cancel,
        limits: Limits,
    ) -> NetResult<WireResponse> {
        if request.url.scheme == "https" {
            return Err(NetError::Url(
                "https needs a TLS backend; enable net-backend-tls".to_string(),
            ));
        }
        cancel.check().map_err(|_| NetError::Cancelled)?;

        let address = (request.url.host.as_str(), request.url.effective_port())
            .to_socket_addrs()
            .map_err(|error| NetError::Dns(error.to_string()))?
            .next()
            .ok_or_else(|| NetError::Dns(format!("no address for {}", request.url.host)))?;

        let mut stream = TcpStream::connect_timeout(&address, limits.connect).map_err(|error| {
            match error.kind() {
                ErrorKind::TimedOut | ErrorKind::WouldBlock => NetError::Timeout {
                    phase: Phase::Connect,
                },
                _ => NetError::Connect(error.to_string()),
            }
        })?;
        stream
            .set_read_timeout(Some(limits.read))
            .map_err(|error| NetError::Connect(error.to_string()))?;
        stream
            .set_write_timeout(Some(limits.read))
            .map_err(|error| NetError::Connect(error.to_string()))?;

        let head = render_head(request);
        stream
            .write_all(head.as_bytes())
            .map_err(write_error)?;
        if let Some(body) = &request.body {
            stream
                .write_all(body)
                .map_err(write_error)?;
        }
        stream.flush().map_err(write_error)?;

        let bytes = read_capped(&mut stream, cancel, limits)?;
        let parsed = parse::head(&bytes)?;
        let framing = Framing::of(&parsed.headers)?;
        let body = decode(framing, &mut Cursor::new(parsed.rest), limits.max_body)?;

        Ok(WireResponse {
            status: parsed.status,
            headers: parsed.headers,
            body,
            url: request.url.clone(),
        })
    }
}

fn render_head(request: &WireRequest) -> String {
    let mut head = String::with_capacity(256);
    head.push_str(&format!(
        "{} {} HTTP/1.1\r\n",
        request.method.as_str(),
        request.url.target()
    ));
    head.push_str(&format!("host: {}\r\n", request.url.authority()));
    head.push_str("connection: close\r\n");
    // No escaping and no re-checking: `HeaderName` and `HeaderValue` cannot hold
    // a CRLF, so this loop is correct without looking.
    for (name, value) in &request.headers {
        head.push_str(name.as_str());
        head.push_str(": ");
        head.push_str(value.as_str());
        head.push_str("\r\n");
    }
    if let Some(body) = &request.body {
        head.push_str(&format!("content-length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    head
}

fn read_capped(stream: &mut TcpStream, cancel: &Cancel, limits: Limits) -> NetResult<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut head_seen = false;
    loop {
        if cancel.is_cancelled() {
            return Err(NetError::Cancelled);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                bytes.extend_from_slice(&chunk[..read]);
                if bytes.len() as u64 > limits.max_body {
                    return Err(NetError::BodyTooLarge {
                        limit: limits.max_body,
                    });
                }
                head_seen = head_seen || contains(&bytes, b"\r\n\r\n");
            }
            Err(error) => {
                // A deadline only says *when* it expired; the phase says what to
                // fix, and it is knowable: the head lands before the body does.
                return match error.kind() {
                    ErrorKind::TimedOut | ErrorKind::WouldBlock => Err(NetError::Timeout {
                        phase: if head_seen { Phase::Body } else { Phase::Headers },
                    }),
                    _ => Err(NetError::Protocol(error.to_string())),
                };
            }
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn write_error(error: std::io::Error) -> NetError {
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => NetError::Timeout {
            phase: Phase::Write,
        },
        _ => NetError::Connect(error.to_string()),
    }
}
