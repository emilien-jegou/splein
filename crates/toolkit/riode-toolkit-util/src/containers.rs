// Responsibility: Toggle, counter, map, set and list — a signal plus its methods.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use riode_core::reactive::hooks::use_signal;
use riode_core::reactive::signal::Signal;

/// A boolean with a name that says what it is for.
pub fn use_toggle(initial: bool) -> Signal<bool> {
    use_signal(initial)
}

/// An integer with increment, decrement and reset.
#[derive(Clone, Copy)]
pub struct Counter {
    value: Signal<i32>,
    initial: i32,
}

impl Counter {
    /// The current value.
    pub fn get(&self) -> i32 {
        self.value.get()
    }

    /// The underlying signal, for binding into a prop.
    pub fn signal(&self) -> Signal<i32> {
        self.value
    }

    /// Writes an absolute value.
    pub fn set(&self, value: i32) {
        self.value.set(value);
    }

    /// Adds `by` (negative subtracts).
    pub fn add(&self, by: i32) {
        let next = self.value.get() + by;
        self.value.set(next);
    }

    /// Increments by one.
    pub fn increment(&self) {
        self.add(1);
    }

    /// Decrements by one.
    pub fn decrement(&self) {
        self.add(-1);
    }

    /// Returns to the value the hook was created with.
    pub fn reset(&self) {
        self.value.set(self.initial);
    }
}

/// An integer with increment, decrement and reset.
pub fn use_counter(initial: i32) -> Counter {
    Counter {
        value: use_signal(initial),
        initial,
    }
}

/// A `HashMap` as reactive state. Every mutation is one write, so one observer pass.
#[derive(Clone, Copy)]
pub struct Map<K: Clone + Eq + Hash + 'static, V: Clone + 'static> {
    entries: Signal<HashMap<K, V>>,
}

impl<K: Clone + Eq + Hash + 'static, V: Clone + 'static> Map<K, V> {
    /// The whole map.
    pub fn get(&self) -> HashMap<K, V> {
        self.entries.get()
    }

    /// The map as a signal.
    pub fn signal(&self) -> Signal<HashMap<K, V>> {
        self.entries
    }

    /// Inserts or replaces one entry.
    pub fn insert(&self, key: K, value: V) {
        self.entries.update(|map| {
            map.insert(key, value);
        });
    }

    /// Removes one entry.
    pub fn remove(&self, key: &K) {
        self.entries.update(|map| {
            map.remove(key);
        });
    }

    /// One entry, if present.
    pub fn entry(&self, key: &K) -> Option<V> {
        self.entries.get().get(key).cloned()
    }

    /// Empties the map.
    pub fn clear(&self) {
        self.entries.update(HashMap::clear);
    }

    /// How many entries are present.
    pub fn len(&self) -> usize {
        self.entries.get().len()
    }

    /// Whether the map is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.get().is_empty()
    }
}

/// A `HashMap` as reactive state.
pub fn use_map<K: Clone + Eq + Hash + 'static, V: Clone + 'static>() -> Map<K, V> {
    Map {
        entries: use_signal(HashMap::new()),
    }
}

/// A `HashSet` as reactive state.
#[derive(Clone, Copy)]
pub struct Set<T: Clone + Eq + Hash + 'static> {
    items: Signal<HashSet<T>>,
}

impl<T: Clone + Eq + Hash + 'static> Set<T> {
    /// The whole set.
    pub fn get(&self) -> HashSet<T> {
        self.items.get()
    }

    /// The set as a signal.
    pub fn signal(&self) -> Signal<HashSet<T>> {
        self.items
    }

    /// Adds one item.
    pub fn insert(&self, item: T) {
        self.items.update(|set| {
            set.insert(item);
        });
    }

    /// Removes one item.
    pub fn remove(&self, item: &T) {
        self.items.update(|set| {
            set.remove(item);
        });
    }

    /// Whether the set holds `item`.
    pub fn contains(&self, item: &T) -> bool {
        self.items.get().contains(item)
    }

    /// Empties the set.
    pub fn clear(&self) {
        self.items.update(HashSet::clear);
    }

    /// How many items are present.
    pub fn len(&self) -> usize {
        self.items.get().len()
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.items.get().is_empty()
    }
}

/// A `HashSet` as reactive state.
pub fn use_set<T: Clone + Eq + Hash + 'static>() -> Set<T> {
    Set {
        items: use_signal(HashSet::new()),
    }
}

/// A `Vec` as reactive state, with the mutations a list actually needs.
#[derive(Clone, Copy)]
pub struct List<T: Clone + 'static> {
    items: Signal<Vec<T>>,
}

impl<T: Clone + 'static> List<T> {
    /// The whole list.
    pub fn get(&self) -> Vec<T> {
        self.items.get()
    }

    /// The list as a signal — the input a keyed `for` loop reads.
    pub fn signal(&self) -> Signal<Vec<T>> {
        self.items
    }

    /// Appends one item.
    pub fn push(&self, item: T) {
        self.items.update(|items| items.push(item));
    }

    /// Inserts at `index` (clamped to the end).
    pub fn insert(&self, index: usize, item: T) {
        self.items.update(|items| {
            let at = index.min(items.len());
            items.insert(at, item);
        });
    }

    /// Removes at `index`, returning the removed item.
    pub fn remove(&self, index: usize) -> Option<T> {
        let mut removed = None;
        self.items.update(|items| {
            if index < items.len() {
                removed = Some(items.remove(index));
            }
        });
        removed
    }

    /// Moves the item at `from` to `to` — the reorder primitive.
    ///
    /// One write, not a remove plus an insert: a reorder that lands as two
    /// writes rebuilds the list twice and visibly flickers.
    pub fn move_item(&self, from: usize, to: usize) {
        self.items.update(|items| {
            if from < items.len() && to < items.len() && from != to {
                let item = items.remove(from);
                items.insert(to, item);
            }
        });
    }

    /// Keeps only the items the predicate accepts (a filter).
    ///
    /// The predicate runs against a copy, not inside `Signal::update`: that
    /// closure executes while the runtime is mutably borrowed, so the obvious
    /// `rows.retain(|row| filter.get().matches(row))` would panic on re-borrow
    /// instead of filtering.
    pub fn retain(&self, mut keep: impl FnMut(&T) -> bool) {
        let kept: Vec<T> = self
            .items
            .get()
            .into_iter()
            .filter(|item| keep(item))
            .collect();
        self.items.set(kept);
    }

    /// Empties the list.
    pub fn clear(&self) {
        self.items.update(Vec::clear);
    }

    /// How many items are present.
    pub fn len(&self) -> usize {
        self.items.get().len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.items.get().is_empty()
    }
}

/// A `Vec` as reactive state.
pub fn use_list<T: Clone + 'static>() -> List<T> {
    List {
        items: use_signal(Vec::new()),
    }
}
