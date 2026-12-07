// Responsibility: The TCP transport's resolver seam — the budget it keeps and the addresses it tries.

use super::*;

use std::io::Write as _;
use std::net::TcpListener;

use crate::url::Url;
use crate::wire::Method;

/// A resolver that hands back a fixed list — the only way to make a two-address
/// host exist in a test.
struct Fixed(Vec<SocketAddr>);

impl Resolver for Fixed {
    fn resolve(&self, _host: &str, _port: u16) -> std::io::Result<Vec<SocketAddr>> {
        Ok(self.0.clone())
    }
}

/// A resolver that spends the whole budget before answering, which the system
/// resolver does whenever the network it asks is broken.
struct Slow(Duration);

impl Resolver for Slow {
    fn resolve(&self, _host: &str, _port: u16) -> std::io::Result<Vec<SocketAddr>> {
        std::thread::sleep(self.0);
        Ok(Vec::new())
    }
}

fn request(port: u16) -> WireRequest {
    WireRequest {
        method: Method::Get,
        url: Url::parse(&format!("http://example.test:{port}/x")).expect("a test url"),
        headers: Vec::new(),
        body: None,
    }
}

/// A port nothing is listening on: bound, then released, so a connect to it is
/// refused rather than hanging.
fn refused() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    drop(listener);
    address
}

/// Answers exactly one request with `200` and a two-byte body.
fn serve_once() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut head = [0u8; 2048];
            let _ = std::io::Read::read(&mut stream, &mut head);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
            );
            let _ = stream.flush();
        }
    });
    address
}

fn limits(connect: Duration) -> Limits {
    Limits {
        connect,
        read: Duration::from_secs(2),
        max_body: 4096,
    }
}

#[test]
fn a_host_connects_on_an_address_after_the_first_one_refuses() {
    // The stale AAAA ahead of a working A: the first attempt is refused, and the
    // exchange still happens. Trying only the first address turns this into a
    // failure the user cannot act on.
    let live = serve_once();
    let transport = TcpTransport::with_resolver(Fixed(vec![refused(), live]));

    let response = transport
        .exchange(
            &request(live.port()),
            &Cancel::never(),
            limits(Duration::from_secs(2)),
        )
        .expect("the second address connects");

    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"ok");
}

#[test]
fn every_address_refusing_is_reported_as_a_connect_failure() {
    let first = refused();
    let second = refused();
    let transport = TcpTransport::with_resolver(Fixed(vec![first, second]));

    let error = transport
        .exchange(
            &request(first.port()),
            &Cancel::never(),
            limits(Duration::from_secs(2)),
        )
        .expect_err("nothing is listening");

    assert!(matches!(error, NetError::Connect(_) | NetError::Timeout { .. }), "{error:?}");
}

#[test]
fn a_resolver_that_eats_the_budget_names_resolution() {
    // Resolution cannot be interrupted, so the overrun can only be reported —
    // and reporting it as a connect timeout would point at the socket when the
    // time went to the resolver.
    let transport = TcpTransport::with_resolver(Slow(Duration::from_millis(60)));

    let error = transport
        .exchange(
            &request(9),
            &Cancel::never(),
            limits(Duration::from_millis(10)),
        )
        .expect_err("the budget was spent before a connection was attempted");

    assert_eq!(
        error,
        NetError::Timeout {
            phase: Phase::Resolve
        },
        "the phase names the step that ate the budget"
    );
}

/// `https` on the std transport names the transport it needs, and the name is real.
///
/// The old message pointed at a `net-backend-tls` feature that this crate has never declared: a
/// reader following it found nothing. The crate's TLS path is `UreqBackend` behind the `ureq`
/// feature, so that is what the refusal has to say.
#[test]
fn https_names_the_transport_that_can_carry_it() {
    let url = Url::parse("https://example.test/x").expect("a literal url");
    let request = WireRequest {
        method: Method::Get,
        url,
        headers: Vec::new(),
        body: None,
    };
    let error = TcpTransport::new()
        .exchange(&request, &Cancel::never(), Limits::default())
        .expect_err("the std transport has no TLS stack");
    let NetError::Url(message) = error else {
        panic!("a missing TLS transport is a url error, got {error:?}");
    };
    assert!(
        message.contains("ureq"),
        "the refusal must name the door that exists: {message}"
    );
    assert!(
        !message.contains("net-backend-tls"),
        "and never the one that does not: {message}"
    );
}
