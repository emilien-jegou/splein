// Responsibility: The bridge from the cache to a store scope — what persists, how old it may be, and
// the rule that opting in is per call site.

use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

use riode_toolkit_common::{Key, KeyPattern, Shared};
use riode_toolkit_store::Storage;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::client::QueryClient;
use crate::entry::Entry;

/// A value as it sits on disk: the value, and when it was written.
///
/// The timestamp is not decoration. A cache restored without one is a cache that cannot answer the only
/// question a restore has to answer — *is this still worth showing* — so `max_age` would have to be
/// guessed from the file's mtime, which a copy, a sync or a backup rewrites.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Persisted<T> {
    /// Unix **milliseconds** at the write.
    ///
    /// Milliseconds, not seconds, because `max_age` is a `Duration` and a window under a second would
    /// otherwise be rounded to "everything written this second is young". A cache whose smallest expirable
    /// age is one second is a cache with a knob that lies.
    at_ms: u64,
    /// The cached value.
    value: T,
}

/// A rule for which keys may reach the disk.
///
/// Owned rather than borrowed, because the pattern outlives the call that stated it: it is checked on
/// every build of every opted-in call site, not once at install.
struct Allowed(KeyPredicate);

/// A predicate over a key that has been erased to `Any`, because the pattern is built before the
/// entry it will be asked about.
type KeyPredicate = Box<dyn Fn(&dyn Any) -> bool>;

impl Allowed {
    fn of<K: Key + Send + 'static, P: KeyPattern<K> + 'static>(pattern: P) -> Self {
        Self(Box::new(move |key: &dyn Any| {
            key.downcast_ref::<K>()
                .is_some_and(|typed| pattern.matches(typed))
        }))
    }

    fn allows<K: Key + Send + 'static>(&self, key: &K) -> bool {
        (self.0)(key)
    }
}

/// What a cache reads from and writes to a store scope.
///
/// One per client, installed by [`QueryPersister::attach`]. Attaching does not persist anything by
/// itself: a call site opts in with `use_query(..).persist()`, because the privacy question — "should a
/// search-as-you-type query survive a restart" — is answerable only where the query is written.
pub struct QueryPersister {
    storage: Rc<Storage>,
    max_age: Option<Duration>,
    allowed: Option<Allowed>,
}

impl QueryPersister {
    /// Starts configuring a persister for `client`.
    ///
    /// Nothing is installed until [`call`](QueryPersisterBuilder::call): a half-configured persister
    /// would persist into whichever scope happened to be set first.
    pub fn attach(client: Shared<QueryClient>) -> QueryPersisterBuilder {
        QueryPersisterBuilder {
            client,
            storage: None,
            max_age: None,
            allowed: None,
        }
    }

    /// Whether `key` may persist.
    ///
    /// Both halves have to agree: the call site asked, and the persister's pattern (when one was stated)
    /// admits it. A pattern here is for a *library* that wants a ceiling over its own users' choices.
    pub fn allows<K: Key + Send + 'static>(&self, key: &K) -> bool {
        match &self.allowed {
            Some(allowed) => allowed.allows(key),
            None => true,
        }
    }

    /// The key a cached read occupies on disk: the scope, then the key's debug form.
    ///
    /// The debug form is what a key has to offer — `Key` requires `Hash`, `Clone` and `Debug`, and three
    /// of those are not a string. It is stable for as long as the key type's `Debug` impl is, which is the
    /// same promise a `HashMap` key makes; a key whose debug text changes is a cold start, not a bug.
    pub fn disk_key<K: Key + Send>(key: &K) -> String {
        format!("query.{key:?}")
    }

    /// The store this persister writes to.
    pub fn storage(&self) -> &Rc<Storage> {
        &self.storage
    }

    /// Restores one entry from disk, if it is there, parses, and is younger than `max_age`.
    ///
    /// Returns whether anything was restored. The entry is written through
    /// [`Entry::seed`](crate::entry::Entry) rather than `set_data`, because a restored value must keep
    /// its **original age**: stamping it `now` would make every restart look like a fresh fetch and no
    /// value would ever revalidate.
    pub(crate) fn restore<K, T>(&self, entry: &Entry<K, T>)
    where
        K: Key + Send,
        T: Clone + Send + 'static,
        T: DeserializeOwned,
    {
        let key = Self::disk_key(&entry.key);
        let stored: Option<Persisted<T>> = match self.storage.read_json(&key) {
            Ok(stored) => stored,
            Err(error) => {
                // There is something there and it is not this type. Overwriting it silently would lose
                // whatever wrote it; refusing to restore is the recoverable choice.
                tracing::warn!(
                    target: "riode::toolkit",
                    key = key.as_str(),
                    %error,
                    "a persisted query entry did not parse; the entry starts cold"
                );
                return;
            }
        };
        let Some(stored) = stored else {
            return;
        };
        let age = Duration::from_millis(now_ms().saturating_sub(stored.at_ms));
        // `>=`, so a zero window refuses everything: "no older than zero" is "absent".
        if let Some(max_age) = self.max_age {
            if age >= max_age {
                return;
            }
        }
        let at = entry
            .clock
            .now()
            .checked_sub(age)
            .unwrap_or_else(|| entry.clock.now());
        entry.seed(stored.value, Some(at));
    }

    /// Writes one entry's current value to disk, if it has one.
    pub(crate) fn save<T: Serialize>(&self, key: &str, value: &T) -> bool {
        let stored = Persisted {
            at_ms: now_ms(),
            value,
        };
        self.storage.write_json(key, &stored)
    }
}

/// The builder returned by [`QueryPersister::attach`].
pub struct QueryPersisterBuilder {
    client: Shared<QueryClient>,
    storage: Option<Rc<Storage>>,
    max_age: Option<Duration>,
    allowed: Option<Allowed>,
}

impl QueryPersisterBuilder {
    /// The scope entries are written to. `Scope::Cache` is the usual answer: a persisted cache is
    /// losable by definition.
    pub fn store(mut self, storage: Rc<Storage>) -> Self {
        self.storage = Some(storage);
        self
    }

    /// Refuses entries older than `window`: they load as *absent*, not as stale.
    pub fn max_age(mut self, window: Duration) -> Self {
        self.max_age = Some(window);
        self
    }

    /// Restricts persistence to the keys `pattern` admits.
    ///
    /// The second half of the privacy rule: a call site opting in is the first, and a library that owns
    /// a key space can refuse the whole space regardless of what its users wrote.
    pub fn only<K: Key + Send + 'static, P: KeyPattern<K> + 'static>(mut self, pattern: P) -> Self {
        self.allowed = Some(Allowed::of(pattern));
        self
    }

    /// Installs the persister on the client.
    ///
    /// The storage is required: a persister with nowhere to write would silently do nothing, and the
    /// caller's `.persist()` would read as though it worked.
    pub fn call(self) -> Rc<QueryPersister> {
        let Some(storage) = self.storage else {
            panic!(
                "QueryPersister needs a store: call `.store(use_storage(Scope::Cache))` before `.call()`"
            );
        };
        let persister = Rc::new(QueryPersister {
            storage,
            max_age: self.max_age,
            allowed: self.allowed,
        });
        self.client.set_persister(Rc::clone(&persister));
        persister
    }
}

/// Unix milliseconds now. The disk's clock, not the scheduler's: a restored value is compared against how
/// long ago it was *written*, which no injected clock can answer.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// What an opted-in call site knows about its own key and value types.
///
/// The serialisation bounds (`Serialize` + `DeserializeOwned`) hold at `.persist()` and nowhere else, so
/// they are spent there: the plan is two closures built where those bounds are provable.
/// [`UseQueryCall::call`](crate::UseQueryCall) has no such bound on `T` and must not grow one — most
/// cached values are never written to disk, and requiring `serde` of all of them would put a bound on
/// every read in the app.
/// One side of a plan: everything a restore or a save knows, which is the persister and the entry.
type PlanStep<K, T> = Rc<dyn Fn(&QueryPersister, &Entry<K, T>)>;

pub(crate) struct PersistPlan<K: Key + Send, T: Clone + Send + 'static> {
    /// Reads disk into the entry, if there is anything young enough to use.
    pub(crate) restore: PlanStep<K, T>,
    /// Writes the entry's current value to disk.
    pub(crate) save: PlanStep<K, T>,
    /// Whether this key is one the persister admits.
    pub(crate) allows: Rc<dyn Fn(&QueryPersister) -> bool>,
}

impl<K: Key + Send + 'static, T: Clone + Send + Serialize + DeserializeOwned + 'static>
    PersistPlan<K, T>
{
    /// A plan for `key`.
    pub(crate) fn of(key: &K) -> Self {
        let owned = key.clone();
        let disk_key = QueryPersister::disk_key(key);
        Self {
            allows: Rc::new(move |persister: &QueryPersister| persister.allows(&owned)),
            restore: Rc::new(|persister: &QueryPersister, entry: &Entry<K, T>| {
                persister.restore(entry)
            }),
            save: Rc::new(move |persister: &QueryPersister, entry: &Entry<K, T>| {
                if let Some(value) = entry.data.get() {
                    persister.save(&disk_key, &value);
                }
            }),
        }
    }
}
