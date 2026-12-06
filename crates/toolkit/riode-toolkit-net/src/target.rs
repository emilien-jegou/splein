// Responsibility: A request target as a parsed type — path and query, one grammar, nothing else.

use std::fmt;
use std::str::FromStr;

use crate::error::{NetError, NetResult};

/// A path and its query, exactly as they go on the request line.
///
/// The only door is [`FromStr`], and the grammar is a request line's: a space, a
/// control byte, a non-ASCII byte or a `#` each end the target or split it into a
/// second request, so none of them has a representation here. A reference that
/// arrives from a peer (a `Location` header) goes through [`join`](Self::join),
/// which is the same grammar, so a redirect cannot widen what a target is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestTarget {
    path: String,
    query: Option<String>,
}

impl RequestTarget {
    /// The path, always starting with `/`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The query, without its `?`.
    pub fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    /// Appends an already-encoded `key=value` pair to the query.
    ///
    /// The pair is checked, so a caller cannot append a space or a `#` through
    /// this door either; [`encode`](crate::url::encode) is what produces one
    /// that passes without a thought.
    pub fn push_pair(&mut self, pair: &str) -> NetResult<()> {
        checked(pair, "query")?;
        self.push_encoded(pair);
        Ok(())
    }

    /// Appends a pair whose bytes [`encode`](crate::url::encode) produced, so
    /// the check above would be a tautology.
    pub(crate) fn push_encoded(&mut self, pair: &str) {
        self.query = Some(match self.query.take() {
            Some(existing) if !existing.is_empty() => format!("{existing}&{pair}"),
            _ => pair.to_string(),
        });
    }

    /// Resolves a relative reference against this target: a leading slash
    /// replaces the path, a leading `?` replaces the query, anything else is
    /// joined on.
    pub fn join(&self, reference: &str) -> NetResult<Self> {
        if reference.is_empty() {
            return Ok(self.clone());
        }
        if reference.starts_with('/') {
            return reference.parse();
        }
        // A target path never holds a `?`, so the split of the joined text is
        // the split of the reference's own query: one grammar for both of the
        // two remaining forms.
        let joined = match reference.starts_with('?') {
            true => format!("{}{reference}", self.path),
            false => format!("{}/{reference}", self.path.trim_end_matches('/')),
        };
        joined.parse()
    }
}

impl fmt::Display for RequestTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.path)?;
        match &self.query {
            Some(query) if !query.is_empty() => write!(formatter, "?{query}"),
            _ => Ok(()),
        }
    }
}

impl FromStr for RequestTarget {
    type Err = NetError;

    fn from_str(text: &str) -> NetResult<Self> {
        let (path, query) = match text.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (text, None),
        };
        let path = if path.is_empty() { "/" } else { path };
        if !path.starts_with('/') {
            return Err(NetError::Url(format!(
                "a target path starts with `/`: `{text}`"
            )));
        }
        checked(path, "path")?;
        if let Some(query) = query {
            checked(query, "query")?;
        }
        Ok(Self {
            path: path.to_string(),
            query: query.map(str::to_string),
        })
    }
}

/// Refuses the bytes that would end a request line early, split it in two, or
/// arrive at a peer as something other than what was written.
fn checked(text: &str, what: &str) -> NetResult<()> {
    if let Some(byte) = text
        .bytes()
        .find(|byte| *byte <= b' ' || *byte >= 0x7f || *byte == b'#')
    {
        return Err(NetError::Url(format!(
            "{what} holds {:?}: `{text}`",
            byte as char
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> RequestTarget {
        text.parse().expect("a target")
    }

    #[test]
    fn an_empty_target_is_the_root() {
        assert_eq!(parse("").path(), "/");
        assert_eq!(parse("?q=1").to_string(), "/?q=1");
    }

    #[test]
    fn the_bytes_a_request_line_cannot_carry_have_no_representation() {
        for text in ["/a b", "/a\r\nx", "/a#frag", "/é"] {
            assert!(text.parse::<RequestTarget>().is_err(), "{text:?}");
        }
        assert!("/a/b?q=a%20b".parse::<RequestTarget>().is_ok());
    }

    #[test]
    fn a_reference_keeps_the_query_or_replaces_the_path() {
        let base = parse("/a/b?q=1");
        assert_eq!(base.join("?r=2").expect("query only").to_string(), "/a/b?r=2");
        assert_eq!(base.join("/c").expect("absolute").to_string(), "/c");
        assert_eq!(base.join("c").expect("relative").to_string(), "/a/b/c");
    }
}
