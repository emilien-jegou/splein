// Responsibility: HTTP/1.1 response head and body framing, and nothing else.

use crate::error::{NetError, NetResult};

/// One parsed response head.
pub struct Head {
    /// Status code.
    pub status: u16,
    /// Headers, names lowercased.
    pub headers: Vec<(String, String)>,
    /// Everything after the blank line.
    pub rest: Vec<u8>,
}

/// Splits a response into head and remaining bytes.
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

    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }

    Ok(Head {
        status,
        headers,
        rest,
    })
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

/// Decodes `Transfer-Encoding: chunked` when the head announces it.
///
/// A response that is not chunked is returned as-is; a chunked one whose last
/// chunk is missing (the connection dropped mid-body) is a decode error rather
/// than a truncated success.
pub fn body(head: &Head) -> NetResult<Vec<u8>> {
    let chunked = head
        .headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value.eq_ignore_ascii_case("chunked"));
    if !chunked {
        return Ok(head.rest.clone());
    }

    let mut out = Vec::new();
    let mut cursor = 0usize;
    while cursor < head.rest.len() {
        let line_end = find(&head.rest[cursor..], b"\r\n")
            .ok_or_else(|| NetError::Protocol("chunk size not terminated".to_string()))?;
        let length_text = std::str::from_utf8(&head.rest[cursor..cursor + line_end])
            .map_err(|_| NetError::Protocol("chunk size is not utf-8".to_string()))?;
        let length = usize::from_str_radix(length_text.split(';').next().unwrap_or("0").trim(), 16)
            .map_err(|_| NetError::Protocol(format!("bad chunk size: {length_text}")))?;
        cursor += line_end + 2;
        if length == 0 {
            return Ok(out);
        }
        if cursor + length > head.rest.len() {
            return Err(NetError::Protocol("chunk truncated".to_string()));
        }
        out.extend_from_slice(&head.rest[cursor..cursor + length]);
        cursor += length + 2;
    }
    Err(NetError::Protocol("chunked body has no terminator".to_string()))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
