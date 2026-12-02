// Responsibility: The Route contract — an enum is the wire format, and the link parser.

// React Router's `<Route path="/mail/:folder/:id">` plus `useParams::<T>("id")` is
// an unchecked lookup: the path string and the field name are both free-form, so
// a typo compiles and fails at runtime. Here the route *is* the enum, a parameter
// is a field, and a new required parameter is a compile error at every
// construction site — including the ones that build links.

use std::fmt::{self, Display};

/// A destination.
///
/// The round trip through a URI is a *requirement*, not an extra: a route that
/// cannot be printed cannot be deep-linked, restored across a reload, or reached
/// from `riode ipc navigate`.
pub trait Route: Clone + PartialEq + 'static {
    /// The canonical `riode://…` link for this route.
    fn to_uri(&self) -> String;

    /// Parses a link. Strict: an unknown route or a malformed parameter is an
    /// error the caller reports.
    ///
    /// A silent fallback to the default route is the wrong failure here — a
    /// broken desktop shortcut then looks like "the shell ignores me".
    fn from_uri(uri: &str) -> Result<Self, LinkError>
    where
        Self: Sized;
}

/// Why a link did not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// Nothing to parse.
    Empty,
    /// A scheme the router does not own.
    Scheme(String),
    /// A path with no matching route.
    UnknownRoute(String),
    /// A path segment a route needs and the link did not carry.
    MissingParameter(&'static str),
    /// A segment that was there but did not parse into the parameter's type.
    BadParameter {
        /// The parameter name.
        name: &'static str,
        /// What the link actually said.
        value: String,
    },
}

impl Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(formatter, "empty link"),
            Self::Scheme(scheme) => write!(formatter, "unknown link scheme: {scheme}"),
            Self::UnknownRoute(path) => write!(formatter, "unknown route: {path}"),
            Self::MissingParameter(name) => write!(formatter, "missing parameter: {name}"),
            Self::BadParameter { name, value } => {
                write!(formatter, "parameter {name} does not parse: {value}")
            }
        }
    }
}

impl std::error::Error for LinkError {}

/// The scheme every shell link carries.
pub const SCHEME: &str = "riode";

/// Strips the scheme, returning the path and query.
///
/// Accepts `riode://settings/network`, `riode:settings/network` and a bare
/// `settings/network` — a shortcut, an IPC argument and a test all want to say
/// the same thing.
pub fn path_of(uri: &str) -> Result<(&str, &str), LinkError> {
    let rest = uri.trim();
    if rest.is_empty() {
        return Err(LinkError::Empty);
    }
    // A `?query` never names a scheme — `open?url=https://foo` is a bare
    // path with a query, so the scheme probe only sees text before the `?`.
    let scheme_probe = rest.split('?').next().unwrap_or(rest);
    let rest = match scheme_probe.split_once("://") {
        Some((scheme, _)) => {
            if !scheme.eq_ignore_ascii_case(SCHEME) {
                return Err(LinkError::Scheme(scheme.to_string()));
            }
            // Slice the ORIGINAL string: the probe stopped at the query, the
            // tail must keep it.
            &rest[SCHEME.len() + 3..]
        }
        None => {
            // A colon in the first path segment names a scheme (`riode:settings`,
            // `mailto:foo`); one after a slash is part of the path, and a query
            // (`?q=a:b`) never names one. Only the first segment decides.
            let head = rest.split(['/', '?']).next().unwrap_or(rest);
            match head.split_once(':') {
                Some((scheme, _)) if scheme.eq_ignore_ascii_case(SCHEME) => {
                    &rest[SCHEME.len() + 1..]
                }
                Some((scheme, _)) => return Err(LinkError::Scheme(scheme.to_string())),
                None => rest,
            }
        },
    };
    let rest = rest.trim_start_matches('/');
    Ok(match rest.split_once('?') {
        Some((path, query)) => (path, query),
        None => (rest, ""),
    })
}

/// One query parameter, or `None`.
///
/// No percent-decoding on purpose: a shell's parameters are identifiers
/// (a folder name, a settings page), and decoding half of RFC 3986 is how a
/// `%` in a filename becomes a panic. A caller that needs decoding does it at
/// the parse site, where it can report.
pub fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.trim_start_matches('?') == name)
        .map(|(_, value)| value)
}

/// Percent-encodes the query's own separators (`%`, `&`, `=`) in keys and
/// values, so a value carrying one of them cannot corrupt the parse. Encoding
/// *only* the separators keeps the printed form readable: a folder named
/// `a&b=x` arrives as `a%26b%3Dx`, and everything else passes through
/// unchanged.
fn encode_separators(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for c in part.chars() {
        match c {
            '%' => out.push_str("%25"),
            '&' => out.push_str("%26"),
            '=' => out.push_str("%3D"),
            _ => out.push(c),
        }
    }
    out
}

/// Builds the query string from pairs, skipping empty values.
///
/// The read side (`query_param`) does no percent-decoding on purpose: a shell's
/// parameters are identifiers, and decoding half of RFC 3986 is how a `%` in a
/// filename becomes a panic. The write side therefore does the complement —
/// [`encode_separators`] — so the round trip stays injective.
pub fn query_string<'a>(pairs: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> String {
    let parts: Vec<String> = pairs
        .into_iter()
        .filter_map(|(key, value)| {
            value.map(|value| format!("{}={}", encode_separators(key), encode_separators(value)))
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    }
}

/// Joins path segments into a full link, skipping empty ones.
pub fn link_of(segments: &[&str]) -> String {
    let path: Vec<&str> = segments
        .iter()
        .copied()
        .filter(|segment| !segment.is_empty())
        .collect();
    format!("{SCHEME}://{}", path.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes_and_bare_paths_agree() {
        assert_eq!(path_of("riode://settings/network"), Ok(("settings/network", "")));
        assert_eq!(path_of("riode:settings/network"), Ok(("settings/network", "")));
        assert_eq!(path_of("settings/network"), Ok(("settings/network", "")));
        assert_eq!(path_of("RIODE://settings"), Ok(("settings", "")));
        assert_eq!(path_of("RiOdE:settings"), Ok(("settings", "")));
        assert_eq!(path_of("  "), Err(LinkError::Empty));
        assert_eq!(
            path_of("https://example.com"),
            Err(LinkError::Scheme("https".into()))
        );
    }

    #[test]
    fn query_parameters_are_found_by_name() {
        assert_eq!(query_param("query=firefox&sort=asc", "query"), Some("firefox"));
        assert_eq!(query_param("query=firefox", "missing"), None);
    }

    #[test]
    fn separators_in_keys_and_values_survive_the_round_trip() {
        // A folder named `a&b=x%c`: the writer encodes the separators, so the
        // parse still sees one pair and the other keys stay reachable.
        let query = query_string([("folder", Some("a&b=x%c"))]);
        assert_eq!(query, "?folder=a%26b%3Dx%25c");
        assert_eq!(query_param(&query, "folder"), Some("a%26b%3Dx%25c"));

        let query = query_string([("n&ame", Some("v&=w")), ("sort", Some("asc"))]);
        assert_eq!(query_param(&query, "n%26ame"), Some("v%26%3Dw"));
        assert_eq!(query_param(&query, "sort"), Some("asc"));
        // The encoded text is not a new pair boundary: nothing parsed `b` or
        // `x` out of the first value.
        assert_eq!(query_param(&query, "b"), None);
        assert_eq!(query_param(&query, "x%c"), None);
    }

    #[test]
    fn a_foreign_scheme_without_slashes_is_still_rejected() {
        assert_eq!(
            path_of("mailto:foo@bar"),
            Err(LinkError::Scheme("mailto".into()))
        );
        assert_eq!(
            path_of("https:example.com"),
            Err(LinkError::Scheme("https".into()))
        );
        assert_eq!(path_of("riode:settings/network"), Ok(("settings/network", "")));
        // A colon after a slash or inside a query is part of the path, not a scheme.
        assert_eq!(path_of("settings/network?q=a:b"), Ok(("settings/network", "q=a:b")));
    }
}
