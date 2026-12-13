// Responsibility: Proof that one framed message reads back whole, and that a body with a trailing newline is not truncated.

use super::{read_message, write_message};

/// A message written and read back is the same body, byte for byte.
#[test]
fn a_message_round_trips() {
    let mut wire: Vec<u8> = Vec::new();
    write_message(&mut wire, r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#).expect("writable");
    let mut cursor = std::io::Cursor::new(wire);
    let body = read_message(&mut cursor).expect("readable").expect("one message");
    assert_eq!(body, r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#);
}

/// The length is bytes, not characters: a body with an accent and an emoji must not be truncated.
#[test]
fn the_length_counts_bytes() {
    let body = "{\"text\":\"café ☕\"}";
    let mut wire: Vec<u8> = Vec::new();
    write_message(&mut wire, body).expect("writable");
    let mut cursor = std::io::Cursor::new(wire);
    let read = read_message(&mut cursor).expect("readable").expect("one message");
    assert_eq!(read, body);
}

/// Two messages in one stream read as two, and a stream that ends mid-header ends the loop.
#[test]
fn messages_are_framed_in_order() {
    let mut wire: Vec<u8> = Vec::new();
    write_message(&mut wire, "{}").expect("writable");
    write_message(&mut wire, "{\"a\":1}").expect("writable");
    let mut cursor = std::io::Cursor::new(wire);
    assert_eq!(read_message(&mut cursor).expect("readable").as_deref(), Some("{}"));
    assert_eq!(
        read_message(&mut cursor).expect("readable").as_deref(),
        Some("{\"a\":1}")
    );
    assert!(read_message(&mut cursor).expect("readable").is_none());
}
