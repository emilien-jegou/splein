// Responsibility: A URL as a parsed type — scheme, authority and target, each with its own door.

use std::fmt;
use std::str::FromStr;

use crate::authority::Authority;
use crate::error::{NetError, NetResult};
use crate::target::RequestTarget;

/// The schemes a request may name.
///
/// An enum and not a string, because the transport has to know whether it needs
/// a TLS backend: with a string, `https` is a comparison someone can forget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// `http`.
    Http,
    /// `https`.
    Https,
}

impl Scheme {
    /// The spelling in a URL.
    pub fn as_str(self) -> &'static str {
        match self {
            Scheme::Http => "http",
            Scheme::Https => "https",
        }
    }

    /// The port a URL that names none means.
    pub fn default_port(self) -> u16 {
        match self {
            Scheme::Http => 80,
            Scheme::Https => 443,
        }
    }

    /// Whether the exchange must be encrypted — i.e. whether it needs a backend
    /// that can encrypt.
    pub fn is_secure(self) -> bool {
        matches!(self, Scheme::Https)
    }
}

impl fmt::Display for Scheme {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Scheme {
    type Err = NetError;

    /// Only `http` and `https`: a transport that silently sends a `file:`
    /// request nowhere is worse than a refusal.
    fn from_str(text: &str) -> NetResult<Self> {
        match text {
            "http" => Ok(Scheme::Http),
            "https" => Ok(Scheme::Https),
            other => Err(NetError::Url(format!("unsupported scheme: {other}"))),
        }
    }
}

/// Absolute, but only as much as a request needs: scheme, authority, target.
///
/// Every field is a parsed type with a private inside, and the only door into
/// any of them is [`FromStr`]. That is what makes the writer in `transport.rs`
/// correct without re-checking: there is no `String` in here that skipped a
/// grammar, so a `#`, an `@`, a space or a control byte cannot reach a socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    scheme: Scheme,
    authority: Authority,
    target: RequestTarget,
}

impl Url {
    /// Splits `text` into the three parts.
    pub fn parse(text: &str) -> NetResult<Self> {
        let (scheme, rest) = text
            .split_once("://")
            .ok_or_else(|| NetError::Url(format!("missing scheme: {text}")))?;
        let scheme: Scheme = scheme.parse()?;
        // A fragment is client-side state, so a request URL has none: refusing
        // it here names the reason, instead of letting the `#` land inside a
        // path where it would look like a character the peer should read.
        if rest.contains('#') {
            return Err(NetError::Url(format!("a url holds a fragment: `{text}`")));
        }
        // The authority ends at the first delimiter. `?` and `#` count, so a
        // query or fragment with no path is still past the authority rather
        // than being read as part of the host.
        let (authority, tail) = match rest.find(['/', '?', '#']) {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        let authority: Authority = authority.parse()?;
        let target: RequestTarget = match tail.starts_with('?') {
            true => format!("/{tail}").parse()?,
            false => tail.parse()?,
        };
        Ok(Self {
            scheme,
            authority,
            target,
        })
    }

    /// The scheme, i.e. whether this exchange must be encrypted.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// The host and port, as the `Host` header renders them.
    pub fn authority(&self) -> &Authority {
        &self.authority
    }

    /// The path and query, as the request line renders them.
    pub fn target(&self) -> &RequestTarget {
        &self.target
    }

    /// The host as a resolver wants it: IPv6 literals bare.
    pub fn host(&self) -> &str {
        self.authority.host()
    }

    /// The path, always starting with `/`.
    pub fn path(&self) -> &str {
        self.target.path()
    }

    /// The port the URL named, if it named one.
    pub fn port(&self) -> Option<u16> {
        self.authority.port()
    }

    /// The port to connect to, defaulted from the scheme.
    pub fn effective_port(&self) -> u16 {
        self.port().unwrap_or(self.scheme.default_port())
    }

    /// Appends one query parameter, percent-encoding both halves.
    pub fn push_query(&mut self, key: &str, value: &str) {
        self.target.push_encoded(&format!("{}={}", encode(key), encode(value)));
    }

    /// Appends an already-encoded `key=value` pair, checked.
    pub fn push_pair(&mut self, pair: &str) -> NetResult<()> {
        self.target.push_pair(pair)
    }

    /// Resolves `reference` against this URL: an absolute URL wins, otherwise
    /// the target's own grammar decides what it means.
    ///
    /// The reference is peer text (a `Location` header), and it leaves through
    /// the same door as anything else — a redirect cannot widen what a URL is.
    pub fn resolve(&self, reference: &str) -> NetResult<Self> {
        if reference.contains("://") {
            return Self::parse(reference);
        }
        Ok(Self {
            scheme: self.scheme,
            authority: self.authority.clone(),
            target: self.target.join(reference)?,
        })
    }
}

/// Percent-encodes everything outside the unreserved set.
///
/// A query value that contains `&`, `=`, a space or a non-ASCII byte must be
/// encoded or the request means something else; there is no "raw" spelling in
/// the builder for the same reason.
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_or_fragment_without_a_path_is_not_part_of_the_host() {
        let url = Url::parse("http://a.example?q=1").expect("url");
        assert_eq!(url.host(), "a.example");
        assert_eq!(url.target().to_string(), "/?q=1");
        assert!(Url::parse("http://a.example#frag").is_err());
    }

    #[test]
    fn a_port_defaults_from_the_scheme() {
        assert_eq!(Url::parse("http://a.example/").expect("url").effective_port(), 80);
        assert_eq!(
            Url::parse("https://a.example/").expect("url").effective_port(),
            443
        );
        assert!(Url::parse("https://a.example/").expect("url").scheme().is_secure());
    }
}
