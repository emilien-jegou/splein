// Responsibility: The content codings a response body may arrive under, and the one place they are undone.

#[cfg(feature = "net-compression")]
use std::io::Read;

use crate::error::{NetError, NetResult};
use crate::header::{HeaderName, HeaderValue};

/// The codings this crate decodes, and therefore the ones it is willing to advertise.
#[cfg(feature = "net-compression")]
const ACCEPTED: &str = "gzip, deflate";

/// How a response body was compressed on the wire.
///
/// [`Coding::Identity`] is the absence of the header and the absence of work: a body that arrived
/// plain is already the body. The two compressed variants exist because a shell fetches JSON and
/// HTML, and those are the two codings a server picks without being asked twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coding {
    /// No `content-encoding`: the bytes are the body.
    Identity,
    /// `content-encoding: gzip` — RFC 1952.
    Gzip,
    /// `content-encoding: deflate`.
    ///
    /// Two readings have been in the wild since forever: RFC 1951 raw deflate (what the HTTP spec
    /// says) and zlib-wrapped RFC 1950 (what most servers send). Both are accepted, and the raw
    /// reading is only tried after the wrapped one fails — so a body that decodes cleanly as zlib
    /// is never interpreted twice.
    Deflate,
}

impl Coding {
    /// The coding a response head names, refusing one this build cannot undo.
    ///
    /// An unknown coding is an error rather than a body handed back compressed: the bytes would be
    /// neither JSON nor text nor an image, and every consumer above this would read a gzip header
    /// as content.
    pub fn of(headers: &[(HeaderName, HeaderValue)]) -> NetResult<Self> {
        let Some(value) = headers
            .iter()
            .find(|(name, _)| name.is("content-encoding"))
            .map(|(_, value)| value.as_str())
        else {
            return Ok(Self::Identity);
        };
        // A coding list (`gzip, br`) means the codings were applied in order. In practice one is
        // named, and a list is refused rather than guessed at.
        let coding = value.trim().to_ascii_lowercase();
        match coding.as_str() {
            "identity" => Ok(Self::Identity),
            "gzip" | "x-gzip" => Ok(Self::Gzip),
            "deflate" => Ok(Self::Deflate),
            "br" => Err(NetError::Decode(
                "the peer sent a brotli body: this client decodes gzip and deflate, and does not \
                 advertise `br` in accept-encoding"
                    .to_string(),
            )),
            other => Err(NetError::Decode(format!(
                "content-encoding `{other}` is not one this client decodes"
            ))),
        }
    }

    /// The `accept-encoding` value worth advertising, or `None` when the build decodes nothing.
    ///
    /// The header and the decoder are one switch: a build that advertises a coding it cannot undo
    /// turns every response from one server into a `decode:` error.
    pub fn accepted() -> Option<&'static str> {
        #[cfg(feature = "net-compression")]
        {
            Some(ACCEPTED)
        }
        #[cfg(not(feature = "net-compression"))]
        {
            None
        }
    }
}

/// Undoes `coding`, refusing a body that decodes to more than `max_body`.
///
/// The cap is on the **decoded** size, which is the number that matters: a few kilobytes of gzip
/// expands to as much memory as the sender likes, so a cap on the compressed bytes is not a cap at
/// all. Reading stops one byte past `max_body`, which is what makes the refusal cheap.
pub fn decode(coding: Coding, body: Vec<u8>, max_body: u64) -> NetResult<Vec<u8>> {
    match coding {
        Coding::Identity => Ok(body),
        compressed => inflate(compressed, &body, max_body),
    }
}

#[cfg(feature = "net-compression")]
fn inflate(coding: Coding, body: &[u8], max_body: u64) -> NetResult<Vec<u8>> {
    use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};

    fn read(mut reader: impl Read, max_body: u64) -> NetResult<Vec<u8>> {
        let mut decoded = Vec::new();
        // One byte past the cap, so "over the limit" is a fact rather than a guess at an exact fit.
        reader
            .by_ref()
            .take(max_body + 1)
            .read_to_end(&mut decoded)
            .map_err(|error| NetError::Decode(error.to_string()))?;
        if decoded.len() as u64 > max_body {
            return Err(NetError::BodyTooLarge { limit: max_body });
        }
        Ok(decoded)
    }

    match coding {
        Coding::Gzip => read(GzDecoder::new(body), max_body),
        Coding::Deflate => read(ZlibDecoder::new(body), max_body)
            .or_else(|_| read(DeflateDecoder::new(body), max_body)),
        Coding::Identity => Ok(body.to_vec()),
    }
}

#[cfg(not(feature = "net-compression"))]
fn inflate(_coding: Coding, _body: &[u8], _max_body: u64) -> NetResult<Vec<u8>> {
    Err(NetError::Decode(
        "a compressed body needs the `net-compression` feature (gzip and deflate): this build has \
         no decoder, and never advertises one"
            .to_string(),
    ))
}

#[cfg(test)]
#[path = "encoding_tests.rs"]
mod tests;
