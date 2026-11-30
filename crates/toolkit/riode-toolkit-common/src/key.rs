// Responsibility: Request identity as a fingerprint, plus the patterns invalidation matches.

// TanStack Query keys are arrays and invalidation is prefix truncation. An array
// key is untyped (every element crosses an `Any` boundary) and the prefix rule
// only works if every key in the family shares a shape. A Rust key is a struct:
// identity is a hash of its fields, and invalidation is an explicit pattern.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// The identity of one requested resource.
///
/// Blanket-implemented for every `Hash + Clone + 'static` type, so a key is a
/// plain struct with a derive and nothing else: two keys that fingerprint equal
/// are the same request.
pub trait Key: Hash + Clone + std::fmt::Debug + 'static {
    /// This key's identity.
    fn fingerprint(&self) -> u64 {
        fingerprint_of(self)
    }
}

impl<T: Hash + Clone + std::fmt::Debug + 'static> Key for T {}

/// The fingerprint of any hashable value (the one place the hasher is named).
pub fn fingerprint_of<T: Hash + ?Sized>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// A set of keys: what an invalidation clears.
///
/// `invalidate(&*)` is deliberately not "a prefix of an array" — a pattern is a
/// predicate over concrete keys, which is the only form that survives keys with
/// different shapes in one cache.
pub trait KeyPattern<K: Key> {
    /// Whether `key` falls under this pattern.
    fn matches(&self, key: &K) -> bool;
}

/// Every key of this type.
#[derive(Clone, Copy, Debug, Default)]
pub struct All;

impl<K: Key> KeyPattern<K> for All {
    fn matches(&self, _key: &K) -> bool {
        true
    }
}

/// Exactly one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exact<K: Key>(pub K);

impl<K: Key + PartialEq> KeyPattern<K> for Exact<K> {
    fn matches(&self, key: &K) -> bool {
        self.0 == *key
    }
}

/// An arbitrary predicate, for a pattern no enum expresses.
pub struct Pat<K: Key>(Box<dyn Fn(&K) -> bool>);

impl<K: Key> Pat<K> {
    /// Wraps a predicate.
    pub fn new(predicate: impl Fn(&K) -> bool + 'static) -> Self {
        Self(Box::new(predicate))
    }
}

impl<K: Key> KeyPattern<K> for Pat<K> {
    fn matches(&self, key: &K) -> bool {
        (self.0)(key)
    }
}

impl<K: Key> std::fmt::Debug for Pat<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pat(..)")
    }
}
