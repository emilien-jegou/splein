// Responsibility: HTTP/1.1 response head parsing, and nothing else.

use crate::error::{NetError, NetResult};
use crate::header::{pair, HeaderName, HeaderValue};

/// One parsed response head.
#[derive(Debug)]
pub struct Head {
    /// Status code.
    pub status: u16,
    /// Headers, names lowercased by construction.
    pub headers: Vec<(HeaderName, HeaderValue)>,
    /// Everything after the blank line.
    pub rest: Vec<u8>,
}

/// Splits a response into head and remaining bytes.
///
/// Every header line goes through [`header_line`], so a head this function
/// returns has no unparsed field in it: a line without a colon, an empty name,
/// a control byte in a value and an obs-fold continuation are all protocol
/// errors rather than lines silently skipped. Framing and security metadata
/// live in those lines, and a dropped one is a decision made by accident.
pub fn head(bytes: &[u8]) -> NetResult<Head> {
    let end = find(bytes, b"\r\n\r\n")
        .ok_or_else(|| NetError::Protocol("no header terminator".to_string()))?;
    let head = std::str::from_utf8(&bytes[..end])
        .map_err(|_| NetError::Protocol("head is not utf-8".to_string()))?;
    let rest = bytes[end + 4..].to_vec();

    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| NetError::Protocol("empty response".to_string()))?;
    let status = parse_status(status_line)?;

    let headers = lines
        .map(header_line)
        .collect::<NetResult<Vec<_>>>()?;

    Ok(Head {
        status,
        headers,
        rest,
    })
}

/// One header line as a name and a value, or the reason it is not one.
///
/// Shared with the chunked trailer section: a trailer field is a header field,
/// so it is held to the same grammar instead of being skipped.
pub(crate) fn header_line(line: &str) -> NetResult<(HeaderName, HeaderValue)> {
    let (name, value) = line.split_once(':').ok_or_else(|| {
        NetError::Protocol(format!("header line without a colon: `{line}`"))
    })?;
    pair(name.trim(), value.trim())
}

fn parse_status(line: &str) -> NetResult<u16> {
    let mut parts = line.split(' ');
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/") {
        return Err(NetError::Protocol(format!("bad status line: {line}")));
    }
    parts
        .next()
        .ok_or_else(|| NetError::Protocol("missing status code".to_string()))?
        .parse::<u16>()
        .map_err(|_| NetError::Protocol(format!("bad status code: {line}")))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
