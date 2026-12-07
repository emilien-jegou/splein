// Responsibility: Namespace — one crate's key space inside a scope.

use std::time::Duration;

use riode_core::reactive::signal::Signal;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::handle::Handle;
use crate::persist::persist_in;
use crate::record::{record_in, UseRecord};
use crate::scope::Scope;
use crate::value::{cached_in, scoped_in, Cached};

/// One crate's key space inside a scope.
///
/// Every key in a scope shares one directory, so two crates that both store
/// `theme.accent` — a settings pane and a plugin — quietly overwrite each
/// other, and the loser's value is gone with no error to trace. A namespace
/// prefixes every key it touches (`theme/accent` becomes `settings/theme/accent`
/// on disk), which makes the collision impossible rather than documented.
///
/// Take one per crate, not per call site:
///
/// ```rust,no_run
/// use riode_toolkit_store::{use_storage, Scope};
///
/// let settings = use_storage(Scope::Persistent).namespace("settings");
/// let volume = settings.stored("audio.volume", 0.8);
/// let theme = settings.record::<String>("theme").call();
/// ```
///
/// The namespace is a prefix over one scope's storage, not a second store: it
/// shares that scope's coalescing queue and its flusher, so a namespace costs
/// nothing. It fixes the scope it was taken from — `stored` lives in that
/// scope, whichever one the storage came from.
#[derive(Clone)]
pub struct Namespace {
    name: String,
    handle: Handle,
}

impl Namespace {
    /// A namespace over `handle`, named `name`.
    pub(crate) fn new(name: String, handle: Handle) -> Self {
        Self { name, handle }
    }

    /// The name this namespace prefixes with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The scope it lives in.
    pub fn scope(&self) -> Scope {
        self.handle.scope()
    }

    /// Every key this namespace owns, with the prefix stripped.
    ///
    /// An unreadable scope is an error, not an empty one: a caller about to write
    /// a default over "no keys" has to see the difference.
    pub fn keys(&self) -> std::io::Result<Vec<String>> {
        self.handle.keys()
    }

    /// Deletes one of this namespace's keys, from disk and from the queue.
    pub fn remove(&self, key: &str) -> bool {
        self.handle.remove(key)
    }

    /// Writes everything this scope has queued, now. Returns how many keys
    /// landed — the whole scope's, since the queue is the scope's.
    pub fn flush(&self) -> usize {
        self.handle.flush()
    }

    /// A typed value in this namespace and its scope, written behind.
    ///
    /// The signal is the source of truth and the file is the durability, the
    /// same contract as [`crate::use_stored`].
    pub fn stored<T>(&self, key: impl Into<String>, default: T) -> Signal<T>
    where
        T: Serialize + DeserializeOwned + Clone + 'static,
    {
        scoped_in(self.handle.clone(), key.into(), default)
    }

    /// A cache entry with a lifetime, in this namespace. Absent after `ttl`.
    pub fn cached<T>(&self, key: impl Into<String>, ttl: Duration) -> Cached<T>
    where
        T: Serialize + DeserializeOwned + Clone + 'static,
    {
        cached_in(self.handle.clone(), key.into(), ttl)
    }

    /// A typed record with a schema version and a migration chain.
    pub fn record<T: Clone + 'static>(&self, key: impl Into<String>) -> UseRecord<T> {
        record_in(self.handle.clone(), key.into())
    }

    /// Attaches durability to a signal you already own.
    pub fn persist<T>(&self, signal: Signal<T>, key: impl Into<String>) -> Signal<T>
    where
        T: Serialize + DeserializeOwned + Clone + 'static,
    {
        persist_in(self.handle.clone(), signal, key.into())
    }
}
