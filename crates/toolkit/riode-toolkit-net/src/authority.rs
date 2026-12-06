// Responsibility: An authority as a parsed type, so a host and port cannot reach a socket unparsed.

use std::fmt;
use std::str::FromStr;

use crate::error::{NetError, NetResult};

/// A host and an optional port: the part of a URL between `://` and the target.
///
/// The only door is [`FromStr`], and the grammar is what one request line can
/// carry. User info (`@`), a fragment (`#`), a query (`?`), a path separator, a
/// space, a control byte and a non-host byte each spell something else to a
/// peer, so none of them has a representation here — a `String` that holds one
/// is not an authority, and `Url` cannot be built out of one.
///
/// An IPv6 literal is stored bracket-free, because std's resolver rejects the
/// brackets; [`Display`](fmt::Display) puts them back for the `Host` header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Authority {
    host: String,
    port: Option<u16>,
}

impl Authority {
    /// The host as a resolver wants it: IPv6 literals bare.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The port the URL named, if it named one.
    pub fn port(&self) -> Option<u16> {
        self.port
    }
}

impl fmt::Display for Authority {
    /// The `Host` header spelling: an IPv6 literal re-bracketed, per RFC 3986.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(formatter, "[{}]", self.host)?;
        } else {
            formatter.write_str(&self.host)?;
        }
        match self.port {
            Some(port) => write!(formatter, ":{port}"),
            None => Ok(()),
        }
    }
}

impl FromStr for Authority {
    type Err = NetError;

    fn from_str(text: &str) -> NetResult<Self> {
        if text.is_empty() {
            return Err(NetError::Url("missing host".to_string()));
        }
        // Checked before the split, so `user:pass@host` is one refusal with one
        // reason rather than a host that happens to hold an `@`.
        for (byte, what) in [
            ('@', "user info"),
            ('#', "a fragment"),
            ('?', "a query"),
            ('/', "a path"),
        ] {
            if text.contains(byte) {
                return Err(NetError::Url(format!(
                    "authority holds {what}: `{text}`"
                )));
            }
        }
        let (host, port) = match text.strip_prefix('[') {
            Some(rest) => literal(rest, text)?,
            None => named(text)?,
        };
        Ok(Self { host, port })
    }
}

/// Splits a bracketed IPv6 authority, where the brackets are what keeps the
/// colons inside the host from reading as a port separator.
fn literal(rest: &str, text: &str) -> NetResult<(String, Option<u16>)> {
    let (host, tail) = rest
        .split_once(']')
        .ok_or_else(|| NetError::Url(format!("unclosed ipv6 literal: `{text}`")))?;
    if host.is_empty() {
        return Err(NetError::Url(format!("empty ipv6 literal: `{text}`")));
    }
    if !host
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.')
    {
        return Err(NetError::Url(format!("bad ipv6 literal: `{host}`")));
    }
    let port = match tail.strip_prefix(':') {
        Some(port) => Some(port_of(port)?),
        None if tail.is_empty() => None,
        None => {
            return Err(NetError::Url(format!(
                "text after an ipv6 literal: `{text}`"
            )));
        }
    };
    Ok((host.to_string(), port))
}

/// Splits a named host from its port. A bare colon-hex host is ambiguous with a
/// port, so it is refused here rather than mis-split.
fn named(text: &str) -> NetResult<(String, Option<u16>)> {
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) => (host, Some(port_of(port)?)),
        None => (text, None),
    };
    if host.contains(':') {
        return Err(NetError::Url(format!(
            "bare ipv6 host needs brackets: `{text}`"
        )));
    }
    if host.is_empty() {
        return Err(NetError::Url(format!("missing host: `{text}`")));
    }
    if let Some(byte) = host.bytes().find(|byte| !is_host_byte(*byte)) {
        return Err(NetError::Url(format!(
            "host holds {:?}: `{host}`",
            byte as char
        )));
    }
    Ok((host.to_string(), port))
}

/// The port digits, as a number. A non-digit is a refusal, not a reason to fall
/// back to "no port": `host:8080abc` names a port the peer would not read.
fn port_of(text: &str) -> NetResult<u16> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(NetError::Url(format!("bad port: `{text}`")));
    }
    text.parse::<u16>()
        .map_err(|_| NetError::Url(format!("bad port: `{text}`")))
}

/// The bytes a registered name may hold: unreserved characters, and `%` for a
/// percent-encoded one. Everything else — whitespace, controls, the delimiters,
/// non-ASCII — is a different request, so it is not a host.
fn is_host_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'%')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Authority {
        text.parse().expect("an authority")
    }

    #[test]
    fn a_port_is_only_digits() {
        assert_eq!(parse("a.example:8080").port(), Some(8080));
        assert!("a.example:8080abc".parse::<Authority>().is_err());
        assert!("a.example:".parse::<Authority>().is_err());
        assert!("a.example:99999".parse::<Authority>().is_err());
        assert_eq!(parse("a.example").port(), None);
    }

    #[test]
    fn the_delimiters_of_a_url_have_no_representation() {
        for text in ["user@a.example", "a.example#x", "a.example?x", "a.example/x"] {
            assert!(text.parse::<Authority>().is_err(), "{text}");
        }
    }

    #[test]
    fn an_ipv6_literal_round_trips_bracketed() {
        let authority = parse("[::1]:8080");
        assert_eq!(authority.host(), "::1");
        assert_eq!(authority.to_string(), "[::1]:8080");
    }
}
