// Responsibility: URL splitting and the percent-encoding a request builder needs.

use crate::error::{NetError, NetResult};

/// Absolute, but only as much as a request needs: scheme, authority, path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    /// `http` or `https`.
    pub scheme: String,
    /// Host, without brackets stripped for IPv6.
    pub host: String,
    /// Explicit port, when the URL names one.
    pub port: Option<u16>,
    /// Path with its leading slash, empty when the URL has none.
    pub path: String,
    /// Query string, without the `?`.
    pub query: Option<String>,
}

impl Url {
    /// Splits `text`. Only `http` and `https` are accepted, because a transport
    /// that silently sends a `file:` request nowhere is worse than a refusal.
    pub fn parse(text: &str) -> NetResult<Self> {
        let (scheme, rest) = text
            .split_once("://")
            .ok_or_else(|| NetError::Url(format!("missing scheme: {text}")))?;
        if scheme != "http" && scheme != "https" {
            return Err(NetError::Url(format!("unsupported scheme: {scheme}")));
        }
        let (authority, tail) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        if authority.is_empty() {
            return Err(NetError::Url("missing host".to_string()));
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
                let port = port
                    .parse::<u16>()
                    .map_err(|_| NetError::Url(format!("bad port: {port}")))?;
                (host.to_string(), Some(port))
            }
            _ => (authority.to_string(), None),
        };
        // IPv6 literals arrive bracketed (`[::1]:8080`); std's resolver needs
        // them bare. A bare colon-hex host is ambiguous with a port, so it is
        // rejected rather than mis-split.
        let host = match (host.starts_with('['), host.ends_with(']')) {
            (true, true) => host[1..host.len() - 1].to_string(),
            (true, false) | (false, true) => {
                return Err(NetError::Url(format!("bad host: {host}")));
            }
            (false, false) if host.contains(':') => {
                return Err(NetError::Url(format!(
                    "bare ipv6 host needs brackets: {host}"
                )));
            }
            (false, false) => host,
        };
        let (path, query) = match tail.find('?') {
            Some(index) => (&tail[..index], Some(tail[index + 1..].to_string())),
            None => (tail, None),
        };
        Ok(Self {
            scheme: scheme.to_string(),
            host,
            port,
            path: if path.is_empty() {
                "/".to_string()
            } else {
                path.to_string()
            },
            query,
        })
    }

    /// The port to connect to, defaulted from the scheme.
    pub fn effective_port(&self) -> u16 {
        self.port
            .unwrap_or(if self.scheme == "https" { 443 } else { 80 })
    }

    /// The `Host` header value (IPv6 literals re-bracketed, per RFC 3986).
    pub fn authority(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        match self.port {
            Some(port) => format!("{host}:{port}"),
            None => host,
        }
    }

    /// Path plus query, as it goes on the request line.
    pub fn target(&self) -> String {
        match &self.query {
            Some(query) if !query.is_empty() => format!("{}?{query}", self.path),
            _ => self.path.clone(),
        }
    }

    /// Resolves `path` against this URL: an absolute URL wins, a leading slash
    /// replaces the path, anything else is joined on.
    pub fn resolve(&self, path: &str) -> NetResult<Self> {
        if path.contains("://") {
            return Self::parse(path);
        }
        let mut next = self.clone();
        next.query = None;
        if let Some((head, query)) = path.split_once('?') {
            next.path = if head.is_empty() {
                self.path.clone()
            } else if head.starts_with('/') {
                head.to_string()
            } else {
                format!("{}/{}", self.path.trim_end_matches('/'), head)
            };
            next.query = Some(query.to_string());
        } else if path.starts_with('/') {
            next.path = path.to_string();
        } else if !path.is_empty() {
            next.path = format!("{}/{}", self.path.trim_end_matches('/'), path);
        }
        Ok(next)
    }

    /// Adds one query parameter, appending to what is already there.
    pub fn push_query(&mut self, key: &str, value: &str) {
        let pair = format!("{}={}", encode(key), encode(value));
        self.query = Some(match self.query.take() {
            Some(existing) if !existing.is_empty() => format!("{existing}&{pair}"),
            _ => pair,
        });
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
