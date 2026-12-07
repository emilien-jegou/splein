// Responsibility: The one way a response body becomes bytes — three framings, one decoder.

use std::io::{BufRead, Read};

use crate::error::{NetError, NetResult};
use crate::header::{HeaderName, HeaderValue};

/// How the end of a body is announced.
///
/// This is the type the old `read_capped` loop was missing: it treated a closed
/// socket as "the body is complete", which is true only for the third variant
/// and only that one. Here "finished" and "the peer stopped talking" are
/// different answers, and only [`decode`] decides which is which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    /// `Content-Length: n` — exactly `n` bytes. Fewer is an error.
    Fixed(u64),
    /// `Transfer-Encoding: chunked` — sized chunks, then a zero chunk and the
    /// trailer section, each terminated by CRLF.
    Chunked,
    /// Neither announced: the close is the terminator, by definition.
    CloseDelimited,
}

/// The longest size line a chunked body may announce.
const MAX_SIZE_LINE: u64 = 64;

/// How many trailer fields are read before the terminating blank line.
const MAX_TRAILERS: usize = 32;

impl Framing {
    /// The framing a response head on the wire announces (RFC 7230 §3.3.3).
    ///
    /// `Transfer-Encoding` wins over `Content-Length` when both are present:
    /// that combination is a request-smuggling shape, and the transfer coding is
    /// the one the bytes actually followed.
    pub fn of(headers: &[(HeaderName, HeaderValue)]) -> NetResult<Self> {
        if value_of(headers, "transfer-encoding")
            .is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
        {
            return Ok(Self::Chunked);
        }
        Self::of_decoded(headers)
    }

    /// The framing of a reader whose transfer coding is already removed.
    ///
    /// What a transport that de-chunks on our behalf (the `ureq` backend) has
    /// left: the announced length, or the close. Named separately rather than
    /// flagged, so no call site can pass the wrong one by accident.
    pub fn of_decoded(headers: &[(HeaderName, HeaderValue)]) -> NetResult<Self> {
        let mut announced = values_of(headers, "content-length");
        let Some(first) = announced.next() else {
            return Ok(Self::CloseDelimited);
        };
        let length = parse_length(first)?;
        for other in announced {
            if parse_length(other)? != length {
                return Err(NetError::Protocol(
                    "two conflicting content-length values".to_string(),
                ));
            }
        }
        Ok(Self::Fixed(length))
    }
}

/// Reads a body under `framing`, refusing anything its framing does not allow.
///
/// The only producer of body bytes in the crate: a premature end has no `Ok` arm
/// to fall into for a fixed-length or chunked body, and a body past `max_body`
/// is [`NetError::BodyTooLarge`] rather than a shorter body.
pub fn decode(framing: Framing, reader: &mut impl BufRead, max_body: u64) -> NetResult<Vec<u8>> {
    match framing {
        Framing::Fixed(length) => fixed(reader, length, max_body),
        Framing::Chunked => chunked(reader, max_body),
        Framing::CloseDelimited => close_delimited(reader, max_body),
    }
}

fn fixed(reader: &mut impl BufRead, length: u64, max_body: u64) -> NetResult<Vec<u8>> {
    if length > max_body {
        return Err(NetError::BodyTooLarge { limit: max_body });
    }
    let mut body = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
    reader
        .take(length)
        .read_to_end(&mut body)
        .map_err(read_error)?;
    if body.len() as u64 != length {
        return Err(NetError::Truncated {
            expected: length,
            received: body.len() as u64,
        });
    }
    Ok(body)
}

fn chunked(reader: &mut impl BufRead, max_body: u64) -> NetResult<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line = line(reader, MAX_SIZE_LINE)?;
        // A chunk extension (`;name=value`) is legal and carries nothing we act on.
        let text = line.split(';').next().unwrap_or_default().trim();
        let size = u64::from_str_radix(text, 16)
            .map_err(|_| NetError::Protocol(format!("bad chunk size: {line}")))?;
        if size == 0 {
            return trailer(reader, body);
        }
        if size > max_body || body.len() as u64 + size > max_body {
            return Err(NetError::BodyTooLarge { limit: max_body });
        }
        let mut chunk = vec![0u8; usize::try_from(size).unwrap_or(0)];
        read_full(reader, &mut chunk)?;
        body.extend_from_slice(&chunk);
        // The two bytes after a chunk are CRLF or the framing is broken; the
        // old `cursor += length + 2` skipped them unchecked.
        let mut terminator = [0u8; 2];
        read_full(reader, &mut terminator)?;
        if &terminator != b"\r\n" {
            return Err(NetError::Protocol(
                "chunk payload not terminated by CRLF".to_string(),
            ));
        }
    }
}

fn trailer(reader: &mut impl BufRead, body: Vec<u8>) -> NetResult<Vec<u8>> {
    for _ in 0..MAX_TRAILERS {
        let line = line(reader, MAX_SIZE_LINE)?;
        if line.is_empty() {
            return Ok(body);
        }
        // Parsed rather than skipped: a trailer field goes through the same
        // grammar as any other, so a broken one is a protocol error here too.
        crate::parse::header_line(&line)?;
    }
    Err(NetError::Protocol("too many trailer fields".to_string()))
}

fn close_delimited(reader: &mut impl BufRead, max_body: u64) -> NetResult<Vec<u8>> {
    let mut body = Vec::new();
    reader
        .take(max_body + 1)
        .read_to_end(&mut body)
        .map_err(read_error)?;
    if body.len() as u64 > max_body {
        return Err(NetError::BodyTooLarge { limit: max_body });
    }
    Ok(body)
}

/// One CRLF-terminated line, refused past `limit` bytes or at a bare EOF.
fn line(reader: &mut impl BufRead, limit: u64) -> NetResult<String> {
    let mut bytes = Vec::new();
    reader
        .take(limit)
        .read_until(b'\n', &mut bytes)
        .map_err(read_error)?;
    if bytes.is_empty() {
        return Err(NetError::Truncated {
            expected: 1,
            received: 0,
        });
    }
    match bytes.strip_suffix(b"\r\n") {
        Some(content) => String::from_utf8(content.to_vec())
            .map_err(|_| NetError::Protocol("framing line is not utf-8".to_string())),
        None => Err(NetError::Protocol(
            "framing line past the limit or not CRLF-terminated".to_string(),
        )),
    }
}

/// Fills `buffer` or fails: a short read here is a truncated body, never a value.
///
/// Hand-rolled rather than `read_exact` so the error can name how many bytes
/// arrived: `read_exact` knows, and does not say.
fn read_full(reader: &mut impl BufRead, buffer: &mut [u8]) -> NetResult<()> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => {
                return Err(NetError::Truncated {
                    expected: buffer.len() as u64,
                    received: filled as u64,
                })
            }
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(NetError::Protocol(error.to_string())),
        }
    }
    Ok(())
}

fn read_error(error: std::io::Error) -> NetError {
    NetError::Protocol(error.to_string())
}

fn parse_length(text: &str) -> NetResult<u64> {
    text.trim()
        .parse::<u64>()
        .map_err(|_| NetError::Protocol(format!("bad content-length: {text}")))
}

fn value_of<'a>(headers: &'a [(HeaderName, HeaderValue)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.is(name))
        .map(|(_, value)| value.as_str())
}

fn values_of<'a>(
    headers: &'a [(HeaderName, HeaderValue)],
    name: &'a str,
) -> impl Iterator<Item = &'a str> + 'a {
    headers
        .iter()
        .filter(move |(key, _)| key.is(name))
        .map(|(_, value)| value.as_str())
}

#[cfg(test)]
#[path = "body_tests.rs"]
mod tests;
