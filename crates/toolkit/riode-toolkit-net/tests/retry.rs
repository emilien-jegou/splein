// Responsibility: The retry policy against a loopback server — two exchanges, and a spent budget.

// `middleware_tests` pins the loop against a scripted transport; this runs the same contract the
// way an app meets it: a client with a policy installed, a socket, and `send`.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Cancel;
use riode_toolkit_net::{use_http_client, Http, RetryPolicy, Url};

/// A one-shot server answering one request per script entry, in order.
///
/// The head of each answer is spelled out rather than derived, because what these tests are about
/// is a header the *policy* reads: `retry-after` has to arrive as the server wrote it.
fn serve_script(script: &'static [(u16, &'static str)]) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("local address");
    std::thread::spawn(move || {
        for (status, extra) in script {
            let Ok((mut stream, _peer)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let end_of_head = line == "\r\n";
                line.clear();
                if end_of_head {
                    break;
                }
            }
            let response =
                format!("HTTP/1.1 {status} X\r\n{extra}content-length: 0\r\nconnection: close\r\n\r\n");
            stream.write_all(response.as_bytes()).ok();
            stream.flush().ok();
        }
    });
    address
}

/// A client with no policy installed: one attempt per send, whatever the status.
fn plain_client(base: &str) -> Http {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    use_http_client()
        .base_url(Url::parse(base).expect("a test URL"))
        .timeout(Duration::from_secs(5))
        .install(&runtime)
}

/// A client with a retry policy whose waits cost nothing, so the test never sleeps.
fn retrying_client(base: &str, policy: RetryPolicy) -> Http {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    use_http_client()
        .base_url(Url::parse(base).expect("a test URL"))
        .timeout(Duration::from_secs(5))
        .retry(policy)
        .install(&runtime)
}

#[test]
fn a_retry_policy_turns_a_503_into_two_exchanges() {
    let address = serve_script(&[(503, "retry-after: 0\r\n"), (200, "")]);
    let http = retrying_client(
        &format!("http://{address}"),
        RetryPolicy::new().with_wait(std::sync::Arc::new(|_| {})),
    );

    let response = http
        .get("/status")
        .send(&Cancel::never())
        .expect("the retried exchange answers");

    assert_eq!(
        response.status(),
        200,
        "the second answer is the one the caller gets"
    );
}

#[test]
fn a_spent_retry_budget_hands_back_the_503_rather_than_an_error() {
    // Two demands, one wait: the second 503 is the answer, not a failure. A retried `GET` the
    // server keeps refusing is still a response the caller can read.
    let address = serve_script(&[(503, "retry-after: 0\r\n"), (503, "retry-after: 0\r\n")]);
    let http = retrying_client(
        &format!("http://{address}"),
        RetryPolicy::new().with_wait(std::sync::Arc::new(|_| {})),
    );

    let response = http
        .get("/status")
        .send(&Cancel::never())
        .expect("a spent budget is not a failure");

    assert_eq!(response.status(), 503);
    assert!(!response.is_success());
}

#[test]
fn a_client_without_a_policy_exchanges_once() {
    // One script entry: if a retry ran, the server would have nothing to accept and the send would
    // fail with a connect or a timeout instead of returning the 503.
    let address = serve_script(&[(503, "retry-after: 0\r\n")]);
    let http = plain_client(&format!("http://{address}"));

    let response = http
        .get("/status")
        .send(&Cancel::never())
        .expect("the single exchange answers");

    assert_eq!(response.status(), 503);
}
