// Responsibility: The std/TCP HTTP/1.1 exchange behind the Transport trait.

use std::io::{Cursor, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use riode_toolkit_common::Cancel;

use crate::body::{decode, Framing};
use crate::error::{NetError, NetResult, Phase};
use crate::parse;
use crate::wire::{WireRequest, WireResponse};

/// The limits one exchange runs under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How long reaching a peer may take, resolution included.
    ///
    /// The budget covers the whole attempt — resolving the host, then every
    /// address the resolver returned — because a deadline for "connect" that
    /// starts after the slowest step is a promise the transport does not keep.
    /// Resolution cannot be interrupted (`std`'s resolver is a blocking call
    /// with no deadline of its own), so an overrun there is *reported* as
    /// [`Phase::Resolve`] rather than silently charged to the connect that
    /// follows it.
    pub connect: Duration,
    /// How long a single read may block (headers and each body chunk).
    pub read: Duration,
    /// How long the whole exchange may take, resolution included.
    ///
    /// The per-read deadlines bound one wait each, which leaves the sum unbounded: a peer that
    /// sends a byte just inside `read`, over and over, never trips one and never finishes. This is
    /// the ceiling on the sum — it covers every phase below it, and each wait is clamped by what is
    /// left of it, so the overrun is bounded rather than the deadline merely noted.
    pub total: Duration,
    /// The largest body worth buffering. A shell is not a browser.
    pub max_body: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(5),
            read: Duration::from_secs(30),
            total: Duration::from_secs(60),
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

/// The clock one exchange is charged against.
///
/// One per exchange, started before resolution and read by every wait below it, so [`Limits::total`]
/// is a property of the request rather than of any single phase. Each wait is clamped by what is
/// left: a deadline that is only *checked* between reads still lets one read run its full length past
/// the budget, which is the gap this closes.
struct Budget {
    started: Instant,
    total: Duration,
}

impl Budget {
    fn start(limits: Limits) -> Self {
        Self {
            started: Instant::now(),
            total: limits.total,
        }
    }

    /// What is left of the whole exchange, or `None` when it is spent.
    fn left(&self) -> Option<Duration> {
        let spent = self.started.elapsed();
        (spent < self.total).then(|| self.total - spent)
    }

    /// The wait one phase may block for: its own deadline, clamped by what the whole exchange has
    /// left.
    fn wait(&self, phase: Duration) -> NetResult<Duration> {
        self.left()
            .map(|left| phase.min(left))
            .ok_or(NetError::Timeout {
                phase: Phase::Exchange,
            })
    }
}

/// HTTP/1.1 over `std::net::TcpStream`, one connection per request.
///
/// Deliberately the smallest implementation that is honest: no keep-alive, no
/// HTTP/2, and no TLS. `https` reports the door it needs rather than pretending
/// to connect — this transport is TLS-free by construction, and the crate's TLS
/// path is a *different* transport: [`UreqBackend`](crate::UreqBackend) behind
/// the `ureq` feature, which brings rustls. Keeping the two apart is the point:
/// a std-only build links no TLS stack at all.
pub struct TcpTransport {
    resolver: Arc<dyn Resolver>,
}

impl Default for TcpTransport {
    fn default() -> Self {
        Self {
            resolver: Arc::new(SystemResolver),
        }
    }
}

impl TcpTransport {
    /// A transport that resolves through the system resolver.
    pub fn new() -> Self {
        Self::default()
    }

    /// A transport whose name resolution is someone else's.
    ///
    /// The seam exists because resolution is the one step a connect budget
    /// cannot control: `std`'s resolver blocks, so the only way to test what
    /// happens when it blocks past the deadline — or to make a two-address host
    /// reachable in a test at all — is to be able to hand one in.
    pub fn with_resolver(resolver: impl Resolver + 'static) -> Self {
        Self {
            resolver: Arc::new(resolver),
        }
    }
}

/// Turning a host into the addresses worth trying, in preference order.
pub trait Resolver: Send + Sync + 'static {
    /// Resolves `host:port`. Blocking, by nature.
    fn resolve(&self, host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>>;
}

/// The resolver the platform gives us.
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolve(&self, host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
        (host, port).to_socket_addrs().map(Iterator::collect)
    }
}

impl Transport for TcpTransport {
    #[tracing::instrument(
        skip_all,
        fields(
            method = request.method.as_str(),
            host = %request.url.host(),
            path = %request.url.path()
        )
    )]
    fn exchange(
        &self,
        request: &WireRequest,
        cancel: &Cancel,
        limits: Limits,
    ) -> NetResult<WireResponse> {
        if request.url.scheme().is_secure() {
            return Err(NetError::Url(
                "https needs a TLS transport: enable the `ureq` feature and install UreqBackend"
                    .to_string(),
            ));
        }
        cancel.check().map_err(|_| NetError::Cancelled)?;

        let host = request.url.host();
        let started = Instant::now();
        let budget = Budget::start(limits);
        let addresses = self
            .resolver
            .resolve(host, request.url.effective_port())
            .map_err(|error| NetError::Dns(error.to_string()))?;
        cancel.check().map_err(|_| NetError::Cancelled)?;
        // Resolution is inside the budget, so an overrun is named for what it
        // was. Charging it to the connect would point the reader at the socket
        // when the time went to the resolver.
        if started.elapsed() >= limits.connect {
            return Err(NetError::Timeout {
                phase: Phase::Resolve,
            });
        }
        // Every address the resolver returned, in its order. A host with a stale
        // AAAA ahead of a working A is not a failure to connect: it is the first
        // of two attempts, and the second one connects.
        let mut attempts = Vec::with_capacity(addresses.len());
        let mut failure = None;
        for address in &addresses {
            // Both ceilings at once: what the connect budget has left, and what the exchange has.
            // Resolution is charged to the second one, so a host that took four seconds to resolve
            // against a tighter total is not given a fresh connect budget.
            let exchange_left = budget.left().ok_or(NetError::Timeout {
                phase: Phase::Exchange,
            })?;
            let attempt = limits
                .connect
                .saturating_sub(started.elapsed())
                .min(exchange_left);
            if attempt.is_zero() {
                failure = Some(NetError::Timeout {
                    phase: Phase::Connect,
                });
                break;
            }
            match TcpStream::connect_timeout(address, attempt) {
                Ok(stream) => return exchange_over(stream, request, cancel, limits, &budget),
                Err(error) => {
                    attempts.push(format!("{address}: {error}"));
                    failure = Some(match error.kind() {
                        ErrorKind::TimedOut | ErrorKind::WouldBlock => NetError::Timeout {
                            phase: Phase::Connect,
                        },
                        _ => NetError::Connect(error.to_string()),
                    });
                }
            }
        }
        Err(failure.unwrap_or_else(|| NetError::Dns(format!("no address for {host}"))))
    }
}

/// The exchange itself, once a connection exists.
fn exchange_over(
    mut stream: TcpStream,
    request: &WireRequest,
    cancel: &Cancel,
    limits: Limits,
    budget: &Budget,
) -> NetResult<WireResponse> {
    // The write deadline, clamped once: a request head is a single write, so the only way for it to
    // outlast the exchange's budget is for the budget to be smaller than the read deadline.
    let send = budget.wait(limits.read)?;
    stream
        .set_write_timeout(Some(send))
        .map_err(|error| NetError::Connect(error.to_string()))?;

    // The transport owns the interrupt, so no read or write site has to
    // remember it: a cancellation shuts the socket down, which wakes a
    // blocked `read` with EOF and a blocked `write` with EPIPE — both then
    // reported as `Cancelled` rather than as a peer that went quiet.
    if let Ok(interrupt) = stream.try_clone() {
        cancel.on_cancel(move || {
            interrupt.shutdown(Shutdown::Both).ok();
        });
    }

    let head = render_head(request);
    stream
        .write_all(head.as_bytes())
        .map_err(|error| write_error(error, cancel))?;
    if let Some(body) = &request.body {
        stream
            .write_all(body)
            .map_err(|error| write_error(error, cancel))?;
    }
    stream.flush().map_err(|error| write_error(error, cancel))?;

    let bytes = read_capped(&mut stream, cancel, limits, budget)?;
    let parsed = parse::head(&bytes)?;
    let framing = Framing::of(&parsed.headers)?;
    let body = decode(framing, &mut Cursor::new(parsed.rest), limits.max_body)?;

    // Built through the constructor, not the struct: the framing said where the body ends, and the
    // content coding says what it is — one place undoes the second.
    WireResponse::received()
        .status(parsed.status)
        .headers(parsed.headers)
        .body(body)
        .url(request.url.clone())
        .max_body(limits.max_body)
        .call()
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

fn read_capped(
    stream: &mut TcpStream,
    cancel: &Cancel,
    limits: Limits,
    budget: &Budget,
) -> NetResult<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut head_seen = false;
    loop {
        if cancel.is_cancelled() {
            return Err(NetError::Cancelled);
        }
        // Re-armed every pass, because the ceiling moves: the wait is this read's own deadline or
        // what the exchange has left, whichever is shorter. That is what turns `total` from a check
        // between reads into a real bound — one read can no longer run its full length past it.
        let wait = budget.wait(limits.read)?;
        let clamped = wait < limits.read;
        stream
            .set_read_timeout(Some(wait))
            .map_err(|error| NetError::Connect(error.to_string()))?;
        match stream.read(&mut chunk) {
            // A shutdown this transport asked for reads as the peer closing;
            // the token is what tells the two apart.
            Ok(0) if cancel.is_cancelled() => return Err(NetError::Cancelled),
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
                if cancel.is_cancelled() {
                    return Err(NetError::Cancelled);
                }
                // A deadline only says *when* it expired; the phase says what to
                // fix, and it is knowable twice over: the head lands before the body does, and a
                // wait that was clamped by the exchange's budget can only have expired on *that*
                // budget — the peer was slow in aggregate, not quiet in one read.
                return match error.kind() {
                    ErrorKind::TimedOut | ErrorKind::WouldBlock => Err(NetError::Timeout {
                        phase: match (clamped, head_seen) {
                            (true, _) => Phase::Exchange,
                            (false, true) => Phase::Body,
                            (false, false) => Phase::Headers,
                        },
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

fn write_error(error: std::io::Error, cancel: &Cancel) -> NetError {
    // The shutdown this transport installs shows up here as a broken pipe or an
    // aborted connection: the token says which it was.
    if cancel.is_cancelled() {
        return NetError::Cancelled;
    }
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => NetError::Timeout {
            phase: Phase::Write,
        },
        _ => NetError::Connect(error.to_string()),
    }
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
