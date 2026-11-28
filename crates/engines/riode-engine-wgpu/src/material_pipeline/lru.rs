// Responsibility: A bounded map that evicts the least recently used entry, not an arbitrary one.

//! The pipeline cache holds compiled WGSL modules keyed by their composition signature. When it is
//! full, *which* module leaves decides whether the next frame recomposes a shader or reuses one —
//! and the previous rule took `keys().next()`, which is an arbitrary entry in a hash order that
//! changes with the keys. A scene using more variants than the bound then evicts the group it is
//! about to draw again, every frame: correct, and the worst possible choice.
//!
//! This is the smallest thing that fixes it: a stamp per entry, the oldest stamp leaves. The scan
//! is linear and only runs when the map is over the bound, which for a 768-entry cache in a scene
//! of thirty paints never happens at all.

use rustc_hash::FxHashMap;
use std::hash::Hash;

pub(super) struct Lru<K, V> {
    entries: FxHashMap<K, (V, u64)>,
    tick: u64,
    bound: usize,
}

impl<K: Copy + Eq + Hash, V: Clone> Lru<K, V> {
    pub(super) fn new(bound: usize) -> Self {
        Self {
            entries: FxHashMap::default(),
            tick: 0,
            bound: bound.max(1),
        }
    }

    /// The entry, stamped as the most recently used.
    pub(super) fn get(&mut self, key: &K) -> Option<V> {
        self.tick += 1;
        let tick = self.tick;
        let entry = self.entries.get_mut(key)?;
        entry.1 = tick;
        Some(entry.0.clone())
    }

    /// The entry, without touching its stamp.
    ///
    /// Test-only on purpose: production code that wants an entry means to *use* it, and a read
    /// that silently skipped the stamp would be a cache that depends on who looked at it.
    #[cfg(test)]
    pub(super) fn peek(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|entry| &entry.0)
    }

    pub(super) fn insert(&mut self, key: K, value: V) {
        self.tick += 1;
        let tick = self.tick;
        self.entries.insert(key, (value, tick));
        while self.entries.len() > self.bound {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, stamp))| *stamp)
                .map(|(key, _)| *key)
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::Lru;

    /// The rule: the entry that leaves is the one unused longest, whatever order the map iterates.
    #[test]
    fn the_least_recently_used_entry_leaves_first() {
        let mut lru: Lru<u64, &'static str> = Lru::new(2);
        lru.insert(1, "one");
        lru.insert(2, "two");
        // Touch the older one: it is now the newest, so `three` must evict `two`.
        assert_eq!(lru.get(&1), Some("one"));
        lru.insert(3, "three");
        assert_eq!(lru.len(), 2);
        assert_eq!(lru.peek(&1), Some(&"one"), "the touched entry survived");
        assert_eq!(lru.peek(&2), None, "the untouched entry was the victim");
        assert_eq!(lru.peek(&3), Some(&"three"));
    }

    /// Re-inserting a key must not consume a second slot: a frame that composes the same group
    /// twice would otherwise evict its own work.
    #[test]
    fn a_repeated_key_replaces_its_entry() {
        let mut lru: Lru<u64, &'static str> = Lru::new(2);
        lru.insert(1, "one");
        lru.insert(1, "one again");
        assert_eq!(lru.len(), 1);
        assert_eq!(lru.peek(&1), Some(&"one again"));
    }

    /// `peek` is an observation, not a use: a stat that reordered the cache would make the cache
    /// depend on who looked at it.
    #[test]
    fn peeking_does_not_reorder_the_cache() {
        let mut lru: Lru<u64, &'static str> = Lru::new(2);
        lru.insert(1, "one");
        lru.insert(2, "two");
        assert_eq!(lru.peek(&1), Some(&"one"));
        lru.insert(3, "three");
        assert_eq!(lru.peek(&1), None, "peeking must not have saved the entry");
    }
}
