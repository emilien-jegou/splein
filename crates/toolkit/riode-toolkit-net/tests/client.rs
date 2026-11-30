// Responsibility: The client against a loopback server — exchange, status, and failures as values.

// The unit tests parse bytes. These run the whole exchange: a real socket, a real
// request line, a real `Response` — and every failure arrives as a `NetError`
// rather than a panic, which is the only reason a shell can render it.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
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

/// A client for `base`, built the way a component builds it.
fn client(base: &str) -> Http {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("shell", || {
        use_http_client()
            .base_url(base)
            .timeout(Duration::from_secs(5))
            .call()
    })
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
    assert_eq!(url.target(), "/?q=a%20b%26c%3Dd");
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
    assert_eq!(good.target(), "/a/b?q=1");
}

#[test]
fn an_ipv6_literal_resolves_bracket_free() {
    // The host is stored bracket-free (std's resolver rejects brackets) but the
    // `Host` header re-brackets per RFC 3986.
    let url = Url::parse("http://[::1]:8080/x").expect("url");
    assert_eq!(url.host, "::1");
    assert_eq!(url.effective_port(), 8080);
    assert_eq!(url.authority(), "[::1]:8080");
    assert_eq!(url.resolve("/y").expect("resolve").authority(), "[::1]:8080");

    let no_port = Url::parse("http://[fe80::1]/").expect("url");
    assert_eq!(no_port.host, "fe80::1");
    assert_eq!(no_port.authority(), "[fe80::1]");
    assert_eq!(no_port.effective_port(), 80);
}

#[test]
fn a_bare_ipv6_host_is_rejected_rather_than_mis_split() {
    // `::1` split on its last colon would read as host `::`, port 1.
    let failure = Url::parse("http://::1/x").expect_err("ambiguous bare ipv6");
    assert!(failure.to_string().contains("brackets"), "{failure:?}");
}
