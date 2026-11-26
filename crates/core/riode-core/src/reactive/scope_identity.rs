// Responsibility: Structural identity for hook scopes, independent of delimiter collisions.

use std::fmt::{self, Write};
use std::rc::Rc;

/// Structural name of one hook scope.
///
/// Equality compares typed segments, never a rendered string, so component paths and list
/// keys may contain any character without escaping rules leaking into identity. The rendered
/// form exists only for diagnostics and the hot-reload registry.
#[derive(Clone, Debug)]
pub(crate) struct ScopeIdentity {
    segments: Rc<[Segment]>,
    rendered: Rc<str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Segment {
    /// A named component or the root path.
    Named(Rc<str>),
    /// A keyed list identity.
    Keyed(Rc<str>),
    /// Position among stable siblings.
    Position(usize),
    /// A scope that cannot be recalled across builds.
    Anonymous(usize),
}

impl ScopeIdentity {
    /// Root identity for a named component.
    pub(crate) fn named(path: &str) -> Self {
        Self::from_segments(vec![Segment::Named(path.into())])
    }

    /// Identity for an anonymous scope that will not survive a rebuild.
    pub(crate) fn anonymous(sequence: usize) -> Self {
        Self::from_segments(vec![Segment::Anonymous(sequence)])
    }

    /// Identity for a keyed list item at the root of a build (no stable parent).
    pub(crate) fn keyed(key: &str) -> Self {
        Self::from_segments(vec![Segment::Keyed(key.into())])
    }

    /// Identity for a keyed child of a stable scope.
    pub(crate) fn with_key(&self, key: &str) -> Self {
        self.extended(Segment::Keyed(key.into()))
    }

    /// Identity for a positional child of a stable scope.
    pub(crate) fn with_position(&self, position: usize) -> Self {
        self.extended(Segment::Position(position))
    }

    /// Identity for a named component nested under a stable scope.
    pub(crate) fn named_child(&self, position: usize, path: &str) -> Self {
        self.extended(Segment::Position(position))
            .extended(Segment::Named(path.into()))
    }

    /// Identity for a named component whose parent is anonymous.
    pub(crate) fn detached_named(path: &str, position: usize) -> Self {
        Self::named(path).with_position(position)
    }

    /// Whether this identity is `root` or one of its descendants.
    pub(crate) fn is_descendant_of(&self, root: &Self) -> bool {
        self.segments.len() >= root.segments.len()
            && self.segments.get(..root.segments.len()) == Some(&root.segments[..])
    }

    /// The identity as a rendered path, for diagnostics and the hot-reload registry.
    pub(crate) fn as_str(&self) -> &str {
        &self.rendered
    }

    /// Shared rendered path, for storage beside an `Rc<str>` consumer.
    pub(crate) fn to_rc_str(&self) -> Rc<str> {
        Rc::clone(&self.rendered)
    }

    fn from_segments(segments: Vec<Segment>) -> Self {
        let rendered = Rc::from(render(&segments));
        Self {
            segments: segments.into(),
            rendered,
        }
    }

    fn extended(&self, segment: Segment) -> Self {
        let mut segments = Vec::with_capacity(self.segments.len() + 1);
        segments.extend_from_slice(&self.segments);
        segments.push(segment);
        Self::from_segments(segments)
    }
}

impl PartialEq for ScopeIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.segments == other.segments
    }
}

impl Eq for ScopeIdentity {}

impl std::hash::Hash for ScopeIdentity {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.segments.hash(state);
    }
}

impl fmt::Display for ScopeIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendered)
    }
}

fn render(segments: &[Segment]) -> String {
    let mut out = String::new();
    for (index, segment) in segments.iter().enumerate() {
        if index > 0 {
            out.push('/');
        }
        match segment {
            Segment::Named(path) => write_escaped(&mut out, path),
            Segment::Keyed(key) => {
                out.push_str("key=");
                write_escaped(&mut out, key);
            }
            Segment::Position(position) => write!(out, "{position}").expect("writing to a String"),
            Segment::Anonymous(sequence) => {
                write!(out, "anon={sequence}").expect("writing to a String");
            }
        }
    }
    out
}

fn write_escaped(out: &mut impl Write, value: &str) {
    for character in value.chars() {
        match character {
            '\\' => out.write_str("\\\\").expect("writing to a String"),
            '/' => out.write_str("\\/").expect("writing to a String"),
            '=' => out.write_str("\\=").expect("writing to a String"),
            other => out.write_char(other).expect("writing to a String"),
        }
    }
}
