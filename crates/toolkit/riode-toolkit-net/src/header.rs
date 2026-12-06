// Responsibility: A header name and a header value as types, so nothing else can hold one unparsed.

use std::fmt;
use std::str::FromStr;

use crate::error::{NetError, NetResult};

/// An HTTP field name.
///
/// The only door is [`FromStr`]: the parse refuses an empty string
/// and anything outside RFC 7230's `tchar` set, and it lowercases what it
/// accepts, so name identity is the stored string. That is what makes the
/// serialisation loop in `transport.rs` correct by construction — a name that
/// could carry a CRLF has no representation, so there is nothing to re-check at
/// the writer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeaderName(String);

/// An HTTP field value.
///
/// Same door, different grammar: a value may hold spaces and any non-ASCII
/// byte, and may not hold a control byte — which is where CR and LF die, and
/// with them header injection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HeaderValue(String);

impl HeaderName {
    /// The name as it goes on the wire: lowercase, a token.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is `name`, case-insensitively.
    ///
    /// The comparison and not the stored form is forgiving: a name that arrives
    /// from a caller or a peer is text, and folding it is cheaper than requiring
    /// every caller to know it is already lowercase.
    pub fn is(&self, name: &str) -> bool {
        self.0.eq_ignore_ascii_case(name)
    }
}

impl HeaderValue {
    /// The value as it goes on the wire.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HeaderName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Display for HeaderValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for HeaderName {
    type Err = NetError;

    fn from_str(text: &str) -> NetResult<Self> {
        if text.is_empty() {
            return Err(NetError::Header("an empty header name".to_string()));
        }
        if !text.bytes().all(is_token_byte) {
            return Err(NetError::Header(format!(
                "header name `{text}` is not a token"
            )));
        }
        Ok(Self(text.to_ascii_lowercase()))
    }
}

impl FromStr for HeaderValue {
    type Err = NetError;

    fn from_str(text: &str) -> NetResult<Self> {
        match text.bytes().find(|byte| is_control(*byte)) {
            Some(byte) => Err(NetError::Header(format!(
                "header value holds control byte {byte:#04x}"
            ))),
            None => Ok(Self(text.to_string())),
        }
    }
}

/// One name and one value, both parsed — the unit a header list holds.
///
/// A free function rather than a tuple constructor so a caller that already has
/// text (a builder, a wire parse) has one call to make and one error to carry.
pub fn pair(name: &str, value: &str) -> NetResult<(HeaderName, HeaderValue)> {
    Ok((name.parse()?, value.parse()?))
}

/// RFC 7230 `tchar`, plus the alphanumerics.
fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

/// Whether a byte is a control character: C0 (CR and LF included) or DEL.
fn is_control(byte: u8) -> bool {
    byte < 0x20 || byte == 0x7f
}

#[cfg(test)]
#[path = "header_tests.rs"]
mod tests;
