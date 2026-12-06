// Responsibility: The header types' grammar — what a name and a value admit, and what they refuse.

use super::*;

#[test]
fn a_header_name_cannot_be_built_from_a_newline() {
    // The whole point of the type: header injection has no spelling.
    let failure = "x-evil\r\nx-injected".parse::<HeaderName>().expect_err("a CRLF is not a token");
    assert!(matches!(failure, NetError::Header(_)), "{failure:?}");

    let smuggled = pair("x-evil", "a\r\nx-injected: 1").expect_err("the value holds a CRLF");
    assert!(matches!(smuggled, NetError::Header(_)), "{smuggled:?}");
}

#[test]
fn a_header_value_cannot_hold_a_control_byte() {
    for byte in 0u8..0x20 {
        let text = format!("a{}b", byte as char);
        assert!(
            text.parse::<HeaderValue>().is_err(),
            "byte {byte:#04x} must be refused"
        );
    }
    assert!("a\u{7f}b".parse::<HeaderValue>().is_err(), "DEL is a control byte");
    assert!("application/json; q=1".parse::<HeaderValue>().is_ok());
    assert!("caf\u{e9}".parse::<HeaderValue>().is_ok(), "obs-text is legal");
}

#[test]
fn a_name_is_stored_lowercased_and_matched_case_insensitively() {
    let name = "Content-Type".parse::<HeaderName>().expect("a token");
    assert_eq!(name.as_str(), "content-type");
    assert!(name.is("CONTENT-TYPE"));
    assert!(!name.is("content-length"));
}

#[test]
fn an_empty_name_and_a_space_in_a_name_are_refused() {
    assert!("".parse::<HeaderName>().is_err());
    assert!("x evil".parse::<HeaderName>().is_err());
    assert!("x:evil".parse::<HeaderName>().is_err());
}
