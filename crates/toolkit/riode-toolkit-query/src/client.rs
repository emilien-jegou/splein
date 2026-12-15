// Responsibility: The shared cache — entry lookup, invalidation, and imperative commands.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_toolkit_common::{clock_of, use_runtime, ClockSlot, Key, KeyPattern, Runtime, Shared};

use crate::entry::{Entry, EntryRead, Observer};
use crate::persist::QueryPersister;

/// One key's slot in the cache, type-erased but able to answer questions about
/// itself without knowing its own types.
struct Slot {
    /// The typed entry, downcast by a caller who knows `K` and `T`.
    value: Rc<dyn Any>,
    /// The key, for devtools and test assertions.
    key_debug: String,
    /// Forces the next read to refetch.
    ///
    /// An `Rc`, not a `Box`, so it can be cloned out of the map before it runs:
    /// clearing freshness dispatches effects synchronously, and an effect that
    /// calls back into the client would meet a borrowed map and panic the frame.
    invalidate: Rc<dyn Fn()>,
    /// Whether a fetch is in flight.
    fetching: Box<dyn Fn() -> bool>,
    /// Tests this slot's key against a pattern the caller supplies.
    matches: MatchFn,
    /// Whether this slot's entry may be evicted at an instant.
    ///
    /// Type-erased for the same reason `fetching` is: the rule lives on the typed entry, and the map
    /// is a map of slots. The answer is "nothing observes it, and nothing has for its window".
    evictable: Box<dyn Fn(Instant) -> bool>,
}

/// The erased pattern test a slot applies to its own key.
type MatchFn = Box<dyn Fn(&dyn KeyMatcher) -> bool>;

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

/// The identity of one cached entry: the caller's fingerprint, and the exact
/// `(K, T)` the entry was asked for.
///
/// A value with equality, not a `u64` that folds those two facts together. The old
/// key hashed the fingerprint *again* together with the `TypeId`, which threw away
/// the one comparison it had — a fold can only be presumed unique — so a collision
/// made `find` answer `None` and `entry` then insert over the live slot, handing
/// one caller's cached value to another. Equality on the pair cannot fold two
/// types together; only the map's own hashing is left, and it compares on the way
/// out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct KeyId {
    /// The caller's key identity (`Key::fingerprint`).
    fingerprint: u64,
    /// The entry's own types — the half that made a bare fingerprint ambiguous.
    types: TypeId,
}

/// The runtime's request cache.
pub struct QueryClient {
    entries: RefCell<HashMap<KeyId, Slot>>,
    /// Where opted-in entries persist, once an app has attached one.
    persister: RefCell<Option<Rc<QueryPersister>>>,
    /// The scheduler's clock, for stamping imperative writes (`set_data`) the
    /// same way a flight stamps a landed value.
    clock: ClockSlot,
}

impl Default for QueryClient {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryClient {
    /// An empty cache, on the system clock.
    pub fn new() -> Self {
        Self {
            entries: RefCell::new(HashMap::new()),
            persister: RefCell::new(None),
            clock: ClockSlot::default(),
        }
    }

    /// An empty cache on an injected clock.
    pub fn with_clock(clock: ClockSlot) -> Self {
        Self {
            entries: RefCell::new(HashMap::new()),
            persister: RefCell::new(None),
            clock,
        }
    }

    /// Installs the store entries persist to. Called by [`QueryPersister::attach`].
    ///
    /// [`QueryPersister::attach`]: crate::QueryPersister::attach
    pub fn set_persister(&self, persister: Rc<QueryPersister>) {
        *self.persister.borrow_mut() = Some(persister);
    }

    /// The installed persister, if any.
    pub fn persister(&self) -> Option<Rc<QueryPersister>> {
        self.persister.borrow().clone()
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
    ///
    /// Crate-only, unlike [`Self::find`]: creating on demand is the hook's move,
    /// and a caller outside the toolkit asks whether an entry exists rather than
    /// allocating one.
    pub(crate) fn entry<K: Key + Send, T: Clone + 'static>(
        &self,
        runtime: &Runtime,
        key: K,
        stale_after: Duration,
        gc_after: Duration,
    ) -> Rc<Entry<K, T>> {
        if let Some(existing) = self.held::<K, T>(&key) {
            return existing;
        }
        // A new key is the moment to collect: the sweep is driven by the cache growing rather than by
        // a timer, so an app that mounts a hundred keys once a day pays for the sweep a hundred times
        // and an app idling on twenty keys pays for none. It cannot collect this entry — it was made
        // a moment ago, and its window has not passed.
        self.sweep(self.clock.now());
        let created = Rc::new(Entry::new(
            runtime,
            self.clock.clone(),
            key,
            stale_after,
            gc_after,
        ));
        let slot = Slot {
            value: Rc::clone(&created) as Rc<dyn Any>,
            key_debug: format!("{:?}", created.key),
            invalidate: {
                let updated_at = created.updated_at;
                Rc::new(move || updated_at.set(None))
            },
            fetching: {
                let fetching = created.fetching;
                Box::new(move || fetching.get())
            },
            matches: {
                let key = created.key.clone();
                Box::new(move |pattern: &dyn KeyMatcher| pattern.matches_any(&key))
            },
            evictable: {
                let entry = Rc::clone(&created);
                Box::new(move |now: Instant| entry.collectible(now))
            },
        };
        // Insert-if-absent, so this can never evict a live entry. `find` above
        // already answered the common case; what is left is a key whose
        // fingerprint collided with a cached one, and the cached entry stands —
        // evicting it would hand its value to a key that never asked for it.
        let wanted = slot.key_debug.clone();
        let mut entries = self.entries.borrow_mut();
        if let Some(held) = entries.get(&slot_of::<K, T>(&created.key)) {
            tracing::debug!(
                target: "riode::toolkit",
                key = held.key_debug.as_str(),
                wanted = wanted.as_str(),
                "query: two keys share one fingerprint; the cached entry stands"
            );
        }
        entries.entry(slot_of::<K, T>(&created.key)).or_insert(slot);
        drop(entries);
        created
    }

    /// A read view of one cached entry, if it exists and its types match.
    ///
    /// The view is [`EntryRead`]: reading is what a caller may do, and
    /// [`Self::set_data`] is the one write.
    pub fn find<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<EntryRead<K, T>> {
        self.held::<K, T>(key).map(EntryRead::new)
    }

    /// The typed entry itself, for the crate's own bookkeeping.
    ///
    /// One downcast, in one place: every internal command that writes an entry
    /// goes through this rather than re-deriving the slot.
    fn held<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<Rc<Entry<K, T>>> {
        let slot = slot_of::<K, T>(key);
        let value = self
            .entries
            .borrow()
            .get(&slot)
            .map(|slot| Rc::clone(&slot.value))?;
        value.downcast::<Entry<K, T>>().ok()
    }

    /// Marks every entry matching `pattern` as needing a refetch.
    ///
    /// The keys are not dropped: a stale value shown while it refreshes is the
    /// whole point, so invalidation clears *freshness*, not data.
    pub fn invalidate<K: Key + Send + 'static, P: KeyPattern<K>>(&self, pattern: &P) -> usize {
        let matcher = Pattern(pattern, std::marker::PhantomData::<K>);
        let actions = self.collect(&matcher);
        let hits = actions.len();
        for action in &actions {
            action();
        }
        hits
    }

    /// Marks every entry stale.
    pub fn invalidate_all(&self) -> usize {
        let actions = self.collect_all();
        let hits = actions.len();
        for action in &actions {
            action();
        }
        hits
    }

    /// The invalidations matching `matcher`, borrowed out so the map is released
    /// before any of them runs.
    fn collect(&self, matcher: &dyn KeyMatcher) -> Vec<Rc<dyn Fn()>> {
        let entries = self.entries.borrow();
        entries
            .values()
            .filter(|slot| (slot.matches)(matcher))
            .map(|slot| Rc::clone(&slot.invalidate))
            .collect()
    }

    /// Every invalidation, by the same rule.
    fn collect_all(&self) -> Vec<Rc<dyn Fn()>> {
        let entries = self.entries.borrow();
        entries
            .values()
            .map(|slot| Rc::clone(&slot.invalidate))
            .collect()
    }

    /// Drops every entry nothing observes whose window has passed, returning how many went.
    ///
    /// This is the whole eviction rule, in one sentence: *an entry lives while somebody reads it, and
    /// for one window after the last reader lets go.* Two consequences are worth naming.
    ///
    /// - A live call site protects its entry regardless of age. Eviction is keyed on readers, not on
    ///   `updated_at`: a value that has been on screen for an hour, being read, is not stale in this
    ///   sense at all.
    /// - A held [`EntryRead`] does not protect anything. It is a *view*, and the signals it reads stay
    ///   valid after the cache forgets the entry; a later mount is a cold fetch, which is exactly what
    ///   a long-forgotten entry means.
    ///
    /// Driven by [`Self::entry`] when a new key appears, and callable directly — a devtools panel or a
    /// test with a manual clock wants to say when, not wait for a mount.
    pub fn sweep(&self, now: Instant) -> usize {
        let mut entries = self.entries.borrow_mut();
        let before = entries.len();
        entries.retain(|_, slot| !(slot.evictable)(now));
        before - entries.len()
    }

    /// Sweeps on the client's own clock.
    pub fn collect_garbage(&self) -> usize {
        self.sweep(self.clock.now())
    }

    /// How many call sites hold a claim on `key`'s entry, if it exists (tests, devtools).
    pub fn observers<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<usize> {
        self.held::<K, T>(key).map(|entry| entry.observers.count())
    }

    /// Takes a claim on `key`'s entry: while the lease lives, [`Self::sweep`] will not touch it.
    ///
    /// The hook holds one per scope, which is what makes "mounted" and "unmounted" the two states the
    /// cache actually knows about.
    pub fn observe<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<Observer> {
        self.held::<K, T>(key).map(|entry| entry.observe())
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
    ///
    /// The seed stamps the value as landed now, so the optimistic write reads
    /// as fresh and is not immediately refetched over.
    pub fn set_data<K: Key + Send, T: Clone + 'static>(&self, key: &K, value: T) -> bool {
        match self.held::<K, T>(key) {
            Some(entry) => {
                entry.seed(value, Some(self.clock.now()));
                true
            }
            None => false,
        }
    }

    /// Reads an entry's value without subscribing to it.
    pub fn get_data<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> Option<T> {
        self.held::<K, T>(key).and_then(|entry| entry.data.get())
    }

    /// Whether a fetch is in flight for `key`.
    pub fn is_fetching<K: Key + Send, T: Clone + 'static>(&self, key: &K) -> bool {
        self.entries
            .borrow()
            .get(&slot_of::<K, T>(key))
            .map(|slot| slot.fetching.get())
            .unwrap_or(false)
    }
}

/// The identity of the entry `key` names, at the type it is read as.
fn slot_of<K: Key + Send, T: 'static>(key: &K) -> KeyId {
    KeyId {
        fingerprint: key.fingerprint(),
        types: TypeId::of::<(K, T)>(),
    }
}

/// The current body's cache.
pub fn use_query_client() -> Shared<QueryClient> {
    query_client_of(&use_runtime())
}

/// `runtime`'s cache, created on first use.
///
/// The door [`use_query_client`] is the ambient shorthand for, named the way every other
/// per-runtime lookup in the toolkit is (`clock_of`, `spawner_of`, `state_of`). A test that holds a
/// runtime takes the cache without standing in a component body.
pub fn query_client_of(runtime: &Runtime) -> Shared<QueryClient> {
    let clock: ClockSlot = ClockSlot::clone(&clock_of(runtime));
    Shared::with(runtime, move || QueryClient::with_clock(clock))
}

#[cfg(test)]
#[path = "eviction_tests.rs"]
mod eviction_tests;
