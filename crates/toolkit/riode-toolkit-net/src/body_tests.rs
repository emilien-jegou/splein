// Responsibility: The body decoder's gates — every premature end and every bad delimiter, as errors.

use std::io::Cursor;

use super::*;
use crate::header::pair;

/// A header list from `(name, value)` pairs, parsed the way a wire read parses.
fn headers(pairs: &[(&str, &str)]) -> Vec<(HeaderName, HeaderValue)> {
    pairs
        .iter()
        .map(|(name, value)| pair(name, value).expect("a legal header"))
        .collect()
}

fn decoded(framing: Framing, bytes: &[u8], max_body: u64) -> NetResult<Vec<u8>> {
    decode(framing, &mut Cursor::new(bytes), max_body)
}

#[test]
fn a_body_shorter_than_its_content_length_is_an_error() {
    // The socket closed mid-body: the old loop called this `Ok`.
    let failure = decoded(Framing::Fixed(10), b"short", 1024).expect_err("truncated");
    assert!(
        matches!(failure, NetError::Truncated { expected: 10, received: 5 }),
        "{failure:?}"
    );
}

#[test]
fn a_body_that_matches_its_content_length_decodes() {
    assert_eq!(decoded(Framing::Fixed(5), b"hello", 1024).expect("complete"), b"hello");
}

#[test]
fn a_body_past_the_limit_is_an_error_not_a_truncation() {
    let failure = decoded(Framing::Fixed(2048), b"x", 1024).expect_err("over the cap");
    assert!(matches!(failure, NetError::BodyTooLarge { limit: 1024 }), "{failure:?}");

    let failure = decoded(Framing::CloseDelimited, &vec![0u8; 1025], 1024).expect_err("over the cap");
    assert!(matches!(failure, NetError::BodyTooLarge { limit: 1024 }), "{failure:?}");
}

#[test]
fn a_chunked_body_decodes_to_its_payloads() {
    let body = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
    assert_eq!(decoded(Framing::Chunked, body, 1024).expect("chunked"), b"hello world");
}

#[test]
fn a_chunk_payload_not_terminated_by_crlf_is_rejected() {
    let body = b"5\r\nhelloXX0\r\n\r\n";
    let failure = decoded(Framing::Chunked, body, 1024).expect_err("bad delimiter");
    assert!(matches!(failure, NetError::Protocol(_)), "{failure:?}");
}

#[test]
fn a_zero_chunk_without_the_final_crlf_is_rejected() {
    // The trailer section must be terminated; the old decoder returned early.
    let failure = decoded(Framing::Chunked, b"0\r\n", 1024).expect_err("no terminator");
    assert!(matches!(failure, NetError::Truncated { .. }), "{failure:?}");
}

#[test]
fn a_trailer_field_goes_through_the_header_grammar() {
    assert_eq!(
        decoded(Framing::Chunked, b"1\r\na\r\n0\r\nx-sum: 1\r\n\r\n", 1024).expect("trailers"),
        b"a"
    );
    let failure = decoded(Framing::Chunked, b"1\r\na\r\n0\r\nnot-a-header\r\n\r\n", 1024)
        .expect_err("a trailer without a colon");
    assert!(matches!(failure, NetError::Protocol(_)), "{failure:?}");
}

#[test]
fn the_framing_is_read_from_the_head_rather_than_guessed() {
    assert_eq!(
        Framing::of(&headers(&[("transfer-encoding", "chunked")])).expect("chunked"),
        Framing::Chunked
    );
    assert_eq!(
        Framing::of(&headers(&[("content-length", "12"), ("connection", "close")])).expect("fixed"),
        Framing::Fixed(12)
    );
    assert_eq!(Framing::of(&headers(&[])).expect("close"), Framing::CloseDelimited);
    // Transfer-Encoding wins: the bytes followed the coding, not the length.
    assert_eq!(
        Framing::of(&headers(&[("content-length", "12"), ("transfer-encoding", "chunked")]))
            .expect("chunked"),
        Framing::Chunked
    );
}

#[test]
fn two_conflicting_content_lengths_are_a_protocol_error() {
    let failure = Framing::of(&headers(&[("content-length", "1"), ("content-length", "2")]))
        .expect_err("smuggling shape");
    assert!(matches!(failure, NetError::Protocol(_)), "{failure:?}");
}
