// Responsibility: Drives the HTTP client headlessly against a loopback server it starts itself.

// `cargo run -p riode-toolkit-net --example client`. The server is two dozen lines
// of `TcpListener` on purpose: it makes the exchange visible without a network,
// and it lets the assertions be about what was actually on the wire.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::Cancel;
use riode_toolkit_net::{use_http_client, HeaderName, HeaderValue, NetError, Url};

fn main() {
    let address = serve(2);
    live(address);
    let refused = dead();
    println!("refused as a value: {refused}");
    assert!(matches!(refused, NetError::Connect(_)), "a closed port is a connect failure");
    println!("ok");
}

/// Answers `count` requests, echoing the request target back as JSON.
fn serve(count: usize) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local address");
    std::thread::spawn(move || {
        for stream in listener.incoming().take(count) {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
            let mut target = String::from("/");
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if line.starts_with(|c: char| c.is_ascii_uppercase()) {
                    target = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                }
                let end_of_head = line == "\r\n";
                line.clear();
                if end_of_head {
                    break;
                }
            }
            let body = format!("{{\"target\":\"{target}\"}}");
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
            stream.flush().ok();
        }
    });
    address
}

/// One successful exchange, plus a query string that has to be escaped to mean anything.
fn live(address: SocketAddr) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let http = cx.enter_keyed("shell", || {
        use_http_client()
            .base_url(Url::parse(&format!("http://{address}")).expect("a loopback URL"))
            // A default header is a parsed pair: the builder cannot refuse one,
            // so there is nothing here that could inject a line.
            .header(
                "user-agent".parse::<HeaderName>().expect("a token"),
                "riode-example".parse::<HeaderValue>().expect("no control byte"),
            )
            .timeout(Duration::from_secs(5))
            .call()
    });

    let response = http
        .get("/status")
        .send(&Cancel::never())
        .expect("loopback answers");
    println!("GET /status -> {} {}", response.status(), response.text());
    assert_eq!(response.status(), 200);
    assert!(response.is_success());

    // `&` and a space in a query value have to be encoded, or the request means
    // something the caller did not ask for.
    let echoed = http
        .get("/echo")
        .query("q", "a b&c")
        .send(&Cancel::never())
        .expect("loopback answers");
    let text = echoed.text();
    println!("GET /echo?q=a b&c -> {text}");
    assert!(text.contains("q=a%20b%26c"), "the query value must arrive escaped");

    let base = Url::parse(&format!("http://{address}")).expect("url");
    println!("base: authority={} target={}", base.authority(), base.target());
}

/// Nothing is listening: the failure is a value, not a panic and not a hang.
fn dead() -> NetError {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let http = cx.enter_keyed("shell", || {
        use_http_client()
            .base_url(Url::parse("http://127.0.0.1:1").expect("a loopback URL"))
            .connect_timeout(Duration::from_millis(250))
            .call()
    });
    http.get("/never")
        .send(&Cancel::never())
        .expect_err("nothing listens on port 1")
}
