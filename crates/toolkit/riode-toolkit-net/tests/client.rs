// Responsibility: The client against a loopback server — exchange, status, and failures as values.

// The unit tests parse bytes. These run the whole exchange: a real socket, a real
// request line, a real `Response` — and every failure arrives as a `NetError`
// rather than a panic, which is the only reason a shell can render it.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Cancel;
use riode_toolkit_net::{use_http_client, Http, NetError, Url};

/// A one-shot HTTP server answering `count` requests with `status` and `body`.
fn serve(count: usize, status: u16, body: &'static str) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local address");
    std::thread::spawn(move || {
        for stream in listener.incoming().take(count) {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let end_of_head = line == "\r\n";
                line.clear();
                if end_of_head {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
            stream.flush().ok();
        }
    });
    address
}

/// A one-shot server answering `response` verbatim, whatever it says about
/// itself — the only way to send a head that lies about its body.
fn serve_raw(response: &'static str) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local address");
    std::thread::spawn(move || {
        for stream in listener.incoming().take(1) {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let end_of_head = line == "\r\n";
                line.clear();
                if end_of_head {
                    break;
                }
            }
            stream.write_all(response.as_bytes()).ok();
            stream.flush().ok();
        }
    });
    address
}

/// A client for `base`, installed on a runtime of this test's own.
///
/// The same call a component body makes, minus the body: `install` takes the runtime, so there is
/// no `ambient_guard`, no `Cx` and no key to invent. One per test also means one client per runtime,
/// which is the contract `call()` enforces with a warning it never has to print here.
fn client(base: &str) -> Http {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    use_http_client()
        .base_url(Url::parse(base).expect("a test URL"))
        .timeout(Duration::from_secs(5))
        .install(&runtime)
}

#[test]
fn an_exchange_lands_with_its_status_headers_and_body() {
    let address = serve(1, 200, r#"{"ok":true}"#);
    let http = client(&format!("http://{address}"));

    let response = http
        .get("/status")
        .send(&Cancel::never())
        .expect("the loopback server answers");

    assert_eq!(response.status(), 200);
    assert!(response.is_success());
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert_eq!(response.text(), r#"{"ok":true}"#);
    assert_eq!(response.json::<serde_json::Value>().expect("json"), serde_json::json!({"ok": true}));
}

#[test]
fn a_query_value_that_would_change_the_meaning_is_escaped() {
    let address = serve(1, 200, r#"{"ok":true}"#);
    let url = Url::parse(&format!("http://{address}")).expect("url");

    let mut url = url;
    url.push_query("q", "a b&c=d");
    // `&`, `=` and a space would split or truncate the query if sent raw.
    assert_eq!(url.target().to_string(), "/?q=a%20b%26c%3Dd");
}

#[test]
fn a_failing_status_is_only_an_error_when_the_caller_asks() {
    let address = serve(1, 500, "boom");
    let http = client(&format!("http://{address}"));

    let response = http
        .get("/explode")
        .send(&Cancel::never())
        .expect("a 500 is a response, not a transport failure");
    assert_eq!(response.status(), 500);
    assert!(!response.is_success());

    let refused = response.error_for_status().expect_err("asked for an error");
    assert!(matches!(refused, NetError::Http { status: 500, .. }), "{refused:?}");
}

#[test]
fn a_short_payload_is_not_a_response() {
    // The head announces 64 bytes and the server closes after 10: the connection
    // ending is not the body ending, and the old decoder called it `Ok`.
    let address = serve_raw("HTTP/1.1 200 OK\r\ncontent-length: 64\r\nconnection: close\r\n\r\nten bytes!");
    let http = client(&format!("http://{address}"));

    let failure = http
        .get("/short")
        .send(&Cancel::never())
        .expect_err("a truncated body is not a response");
    assert!(matches!(failure, NetError::Truncated { .. }), "{failure:?}");
}

#[test]
fn a_crlf_in_a_header_never_reaches_the_request_line() {
    // Nothing listens on port 1: if the header were sent, this would be a
    // `Connect` error. It is a `Header` one, so the refusal comes before any
    // socket — and the writer has nothing to check, because the type it reads
    // cannot hold the CRLF.
    let http = client("http://127.0.0.1:1");
    let failure = http
        .get("/inject")
        .header("x-evil", "a\r\nx-injected: 1")
        .send(&Cancel::never())
        .expect_err("a CRLF in a value is refused");
    assert!(matches!(failure, NetError::Header(_)), "{failure:?}");
}

/// A server that accepts one connection, reads the request, and then says
/// nothing — a peer that is alive but silent, which is what a cancellation has to
/// be able to interrupt.
fn serve_silent() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local address");
    std::thread::spawn(move || {
        for stream in listener.incoming().take(1) {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let end_of_head = line == "\r\n";
                line.clear();
                if end_of_head {
                    break;
                }
            }
            // Hold the connection open and never answer.
            std::thread::sleep(Duration::from_secs(30));
            stream.flush().ok();
        }
    });
    address
}

#[test]
fn cancelling_a_blocked_read_returns_cancelled_promptly() {
    // The read deadline is 30 seconds; only the transport's own interrupt can
    // make this return in a fraction of one.
    let address = serve_silent();
    let http = client(&format!("http://{address}"));
    let (cancel, canceller) = riode_toolkit_common::cancel::channel();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        canceller.cancel();
    });

    let started = std::time::Instant::now();
    let failure = http
        .get("/slow")
        .send(&cancel)
        .expect_err("a cancelled exchange is an error, not a response");
    assert!(matches!(failure, NetError::Cancelled), "{failure:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the socket was shut down on cancellation, not waited out: took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_closed_port_is_a_connect_error() {
    let http = client("http://127.0.0.1:1");
    let failure = http
        .get("/never")
        .send(&Cancel::never())
        .expect_err("nothing listens on port 1");
    assert!(matches!(failure, NetError::Connect(_)), "{failure:?}");
}

#[test]
fn https_without_a_backend_says_so_instead_of_pretending() {
    let http = client("https://example.invalid");
    let failure = http
        .get("/")
        .send(&Cancel::never())
        .expect_err("no TLS backend is compiled in");
    assert!(matches!(failure, NetError::Url(_)), "{failure:?}");
    assert!(!failure.to_string().is_empty());
}

#[test]
fn a_malformed_url_is_an_error_before_any_socket() {
    assert!(Url::parse("not a url").is_err());
    assert!(Url::parse("ftp://example.com/x").is_err());
    let good = Url::parse("http://example.com:8080/a/b?q=1").expect("url");
    assert_eq!(good.effective_port(), 8080);
    assert_eq!(good.target().to_string(), "/a/b?q=1");
}

#[test]
fn an_ipv6_literal_resolves_bracket_free() {
    // The host is stored bracket-free (std's resolver rejects brackets) but the
    // `Host` header re-brackets per RFC 3986.
    let url = Url::parse("http://[::1]:8080/x").expect("url");
    assert_eq!(url.host(), "::1");
    assert_eq!(url.effective_port(), 8080);
    assert_eq!(url.authority().to_string(), "[::1]:8080");
    assert_eq!(
        url.resolve("/y").expect("resolve").authority().to_string(),
        "[::1]:8080"
    );

    let no_port = Url::parse("http://[fe80::1]/").expect("url");
    assert_eq!(no_port.host(), "fe80::1");
    assert_eq!(no_port.authority().to_string(), "[fe80::1]");
    assert_eq!(no_port.effective_port(), 80);
}

#[test]
fn a_bare_ipv6_host_is_rejected_rather_than_mis_split() {
    // `::1` split on its last colon would read as host `::`, port 1.
    let failure = Url::parse("http://::1/x").expect_err("ambiguous bare ipv6");
    assert!(failure.to_string().contains("brackets"), "{failure:?}");
}

#[test]
fn an_authority_with_user_info_is_rejected() {
    // `user:pass@host` is not a host with an `@` in it: a peer reads the part
    // before the `@` as credentials, so the authority has no spelling for it.
    let failure = Url::parse("http://user:pass@example.com/x").expect_err("user info");
    assert!(failure.to_string().contains("user info"), "{failure:?}");
    assert!(Url::parse("http://example.com/x").is_ok());
}

#[test]
fn an_authority_with_a_fragment_is_rejected() {
    // A `#` ends the request at the client; a host that held one would send the
    // fragment to a peer as part of the host name.
    let failure = Url::parse("http://example.com#frag/x").expect_err("fragment");
    assert!(failure.to_string().contains("fragment"), "{failure:?}");
}

#[test]
fn an_authority_with_a_control_byte_is_rejected() {
    let failure = Url::parse("http://exa\u{7}mple.com/x").expect_err("control byte");
    assert!(failure.to_string().contains("host holds"), "{failure:?}");
    let space = Url::parse("http://exa mple.com/x").expect_err("space");
    assert!(space.to_string().contains("host holds"), "{space:?}");
}
