// Responsibility: Structural identity for hook scopes, independent of delimiter collisions.

use std::any::Any;
use std::collections::hash_map::DefaultHasher;
use std::fmt::{self, Write};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// A key a hook scope can be identified by: any value that can name itself.
///
/// `Hash` and `Eq` *are* the identity and `'static` is the type tag, so a `&str`,
/// a `String`, an id newtype or a `(u32, &str)` are all keys with no ceremony —
/// and a key of another type is another scope even when it prints the same. The
/// `Debug` form is what a scope renders as, for diagnostics and the element key.
pub trait ScopeKey: Hash + Eq + Clone + fmt::Debug + 'static {}

impl<T: Hash + Eq + Clone + fmt::Debug + 'static> ScopeKey for T {}

/// A keyed scope's key, type-erased and still a value.
///
/// Equality is the key's own: the type it is, and its `Eq`. The text form exists
/// for diagnostics and the element key, never for identity — which is what stops
/// two keys that print alike from sharing one scope and each other's component
/// state, the way `Alpha(7)` and `Beta(7)` did when the key was its `Display`.
#[derive(Clone)]
pub(crate) struct KeyId(Rc<dyn AnyKey>);

/// A key as identity, behind the erasure.
trait AnyKey: fmt::Debug {
    /// The key as `Any`, for the downcast that makes equality typed.
    fn as_any(&self) -> &dyn Any;
    /// Whether `other` is this key.
    fn key_eq(&self, other: &dyn AnyKey) -> bool;
    /// This key's hash.
    fn key_hash(&self) -> u64;
    /// The type's name, for the rendered form.
    fn type_name(&self) -> &'static str;
}

impl<K: ScopeKey> AnyKey for K {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn key_eq(&self, other: &dyn AnyKey) -> bool {
        other.as_any().downcast_ref::<K>() == Some(self)
    }

    fn key_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }

    fn type_name(&self) -> &'static str {
        std::any::type_name::<K>()
    }
}

impl KeyId {
    /// The identity of `key`.
    pub(crate) fn new<K: ScopeKey>(key: K) -> Self {
        Self(Rc::new(key))
    }

    /// The key as a word: its type, then its value.
    ///
    /// The type comes first because a rendered form is what an element key is
    /// built from, and two key types that print one word must not share a node
    /// any more than they share a scope.
    pub(crate) fn rendered(&self) -> String {
        format!("{}:{:?}", self.0.type_name(), self.0)
    }
}

impl PartialEq for KeyId {
    fn eq(&self, other: &Self) -> bool {
        self.0.key_eq(&*other.0)
    }
}

impl Eq for KeyId {}

impl Hash for KeyId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // The type's name and the key's own hash: enough to keep two key types
        // apart in a bucket, and equality does the rest.
        self.0.type_name().hash(state);
        self.0.key_hash().hash(state);
    }
}

impl fmt::Debug for KeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendered())
    }
}

impl fmt::Display for KeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendered())
    }
}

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
    /// A keyed list identity: the key itself, never its rendering.
    Keyed(KeyId),
    /// The container a keyed list belongs to, by packed node identity.
    ///
    /// A segment of its own rather than a `Keyed` one, because it answers a different question: a
    /// key is unique within a list, and the list is what makes it unique at all. Nothing a caller
    /// can write collides with it — the value is a retained node, not a name.
    List(u64),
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
    pub(crate) fn keyed(key: KeyId) -> Self {
        Self::from_segments(vec![Segment::Keyed(key)])
    }

    /// Identity for the list a container's children build.
    ///
    /// The owner of a keyed row, in the only sense that survives a rebuild: the retained node whose
    /// child list the row belongs to. Two lists of the same ids are two containers, so they are two
    /// owners; the same list rebuilt is the same node, so its rows keep their state.
    pub(crate) fn list(owner: u64) -> Self {
        Self::from_segments(vec![Segment::List(owner)])
    }

    /// Identity for a keyed child of a stable scope.
    pub(crate) fn with_key(&self, key: KeyId) -> Self {
        self.extended(Segment::Keyed(key))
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

impl Hash for ScopeIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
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
                write_escaped(&mut out, &key.rendered());
            }
            Segment::List(owner) => {
                write!(out, "list={owner}").expect("writing to a String");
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
