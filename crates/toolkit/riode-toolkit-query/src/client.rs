// Responsibility: The shared cache — entry lookup, invalidation, and imperative commands.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_toolkit_common::{fingerprint_of, use_runtime, Key, KeyPattern, Runtime, Shared};

use crate::entry::Entry;

/// One key's slot in the cache, type-erased but able to answer questions about
/// itself without knowing its own types.
struct Slot {
    /// The typed entry, downcast by a caller who knows `K` and `T`.
    value: Rc<dyn Any>,
    /// The key, for devtools and test assertions.
    key_debug: String,
    /// Forces the next read to refetch.
    invalidate: Box<dyn Fn()>,
    /// Whether a fetch is in flight.
    fetching: Box<dyn Fn() -> bool>,
    /// When the value landed.
    updated_at: Box<dyn Fn() -> Option<Instant>>,
    /// Tests this slot's key against a pattern the caller supplies.
    matches: Box<dyn Fn(&dyn KeyMatcher) -> bool>,
}

/// A pattern test that a slot can apply to its own key.
///
/// Slots are typed, patterns are typed, and invalidation is neither — so the
/// caller hands down an object the slot can ask, instead of the slot having to
/// know every pattern type.
trait KeyMatcher {
    fn matches_any(&self, key: &dyn Any) -> bool;
}

struct Pattern<'a, K: Key, P: KeyPattern<K>>(&'a P, std::marker::PhantomData<K>);

impl<'a, K: Key + 'static, P: KeyPattern<K>> KeyMatcher for Pattern<'a, K, P> {
    fn matches_any(&self, key: &dyn Any) -> bool {
        key.downcast_ref::<K>()
            .map(|typed| self.0.matches(typed))
            .unwrap_or(false)
    }
}

/// The runtime's request cache.
pub struct QueryClient {
    entries: RefCell<HashMap<u64, Slot>>,
}

impl Default for QueryClient {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryClient {
    /// An empty cache.
    pub fn new() -> Self {
        Self {
            entries: RefCell::new(HashMap::new()),
        }
    }

    /// How many entries are cached (tests, devtools).
    pub fn len(&self) -> usize {
        self.entries.borrow().len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    /// Every cached key, as debug text.
    pub fn keys(&self) -> Vec<String> {
        self.entries
            .borrow()
            .values()
            .map(|slot| slot.key_debug.clone())
            .collect()
    }

    /// The entry for `key`, creating it on first use.
    pub fn entry<K: Key + Send, T: Clone + 'static>(
        &self,
        runtime: &Runtime,
        key: K,
        stale_after: Duration,
    ) -> Rc<Entry<K, T>> {
        let slot = slot_of::<K, T>(&key);
        if let Some(existing) = self.find::<K, T>(&key) {
            return existing;
        }
        let created = Rc::new(Entry::new(runtime, key, stale_after));
        self.entries.borrow_mut().insert(
            slot,
            Slot {
                value: Rc::clone(&created) as Rc<dyn Any>,
                key_debug: format!("{:?}", created.key),
                invalidate: {
                    let updated_at = created.updated_at;
                    Box::new(move || updated_at.set(None))
                },
                fetching: {
                    let fetching = created.fetching;
                    Box::new(move || fetching.get())
                },
                updated_at: {
                    let updated_at = created.updated_at;
                    Box::new(move || updated_at.get())
                },
                matches: {
                    let key = created.key.clone();
                    Box::new(move |pattern: &dyn KeyMatcher| pattern.matches_any(&key))
                },
            },
        );
        created
    }

    /// One cached entry, if it exists and its types match.
    pub fn find<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<Rc<Entry<K, T>>> {
        let slot = slot_of::<K, T>(key);
        let value = self.entries.borrow().get(&slot).map(|slot| Rc::clone(&slot.value))?;
        value.downcast::<Entry<K, T>>().ok()
    }

    /// Marks every entry matching `pattern` as needing a refetch.
    ///
    /// The keys are not dropped: a stale value shown while it refreshes is the
    /// whole point, so invalidation clears *freshness*, not data.
    pub fn invalidate<K: Key + Send + 'static, P: KeyPattern<K>>(&self, pattern: &P) -> usize {
        let matcher = Pattern(pattern, std::marker::PhantomData::<K>);
        let mut hits = 0;
        for slot in self.entries.borrow().values() {
            if (slot.matches)(&matcher) {
                (slot.invalidate)();
                hits += 1;
            }
        }
        hits
    }

    /// Marks every entry stale.
    pub fn invalidate_all(&self) -> usize {
        let entries = self.entries.borrow();
        for slot in entries.values() {
            (slot.invalidate)();
        }
        entries.len()
    }

    /// Drops one entry. A later mount is a cold fetch.
    pub fn remove<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> bool {
        self.entries
            .borrow_mut()
            .remove(&slot_of::<K, T>(key))
            .is_some()
    }

    /// Seeds an existing entry — an optimistic write, or a value that arrived
    /// over some other channel.
    pub fn set_data<K: Key + Send, T: Clone + 'static>(&self, key: &K, value: T) -> bool {
        match self.find::<K, T>(key) {
            Some(entry) => {
                entry.data.set(Some(value));
                entry.status.set(crate::status::QueryStatus::Success);
                entry.error.set(None);
                true
            }
            None => false,
        }
    }

    /// Reads an entry's value without subscribing to it.
    pub fn get_data<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<T> {
        self.find::<K, T>(key).and_then(|entry| entry.data.get())
    }

    /// Whether a fetch is in flight for `key`.
    pub fn is_fetching<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> bool {
        self.entries
            .borrow()
            .get(&slot_of::<K, T>(key))
            .map(|slot| (slot.fetching)())
            .unwrap_or(false)
    }
}

/// The map key: the caller's fingerprint, disambiguated by the entry's types.
///
/// Without the `TypeId`, two different key types with equal hashes would share
/// an entry — which is exactly the class of bug a typed key exists to prevent.
fn slot_of<K: Key + Send, T: 'static>(key: &K) -> u64 {
    fingerprint_of(&(key.fingerprint(), TypeId::of::<(K, T)>()))
}

/// The runtime's cache.
pub fn use_query_client() -> Shared<QueryClient> {
    Shared::with(&use_runtime(), QueryClient::new)
}
