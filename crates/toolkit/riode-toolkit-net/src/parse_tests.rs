// Responsibility: The head parser's gates — a malformed field is a protocol error, not a skip.

use super::*;

#[test]
fn a_header_line_without_a_colon_is_a_protocol_error() {
    let failure = head(b"HTTP/1.1 200 OK\r\nthis is not a header\r\n\r\n").expect_err("no colon");
    assert!(matches!(failure, NetError::Protocol(_)), "{failure:?}");
}

#[test]
fn an_empty_header_name_is_a_protocol_error() {
    let failure = head(b"HTTP/1.1 200 OK\r\n: value\r\n\r\n").expect_err("empty name");
    assert!(matches!(failure, NetError::Header(_)), "{failure:?}");
}

#[test]
fn a_folded_continuation_cannot_vanish() {
    // The continuation line would otherwise disappear, taking whatever it
    // carried with it.
    let failure = head(b"HTTP/1.1 200 OK\r\nx-long: a\r\n b\r\n\r\n").expect_err("obs-fold");
    assert!(matches!(failure, NetError::Protocol(_)), "{failure:?}");
}

#[test]
fn a_head_splits_into_typed_fields_and_the_remaining_bytes() {
    let parsed = head(b"HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\ncontent-length: 4\r\n\r\nbody")
        .expect("a well-formed head");
    assert_eq!(parsed.status, 404);
    assert_eq!(parsed.headers.len(), 2);
    assert_eq!(parsed.headers[0].0.as_str(), "content-type");
    assert_eq!(parsed.headers[0].1.as_str(), "text/plain");
    assert_eq!(parsed.rest, b"body");
}
