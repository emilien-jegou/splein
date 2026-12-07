// Responsibility: use_stored and use_cached — a typed value backed by a scope.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::use_interval_once;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::handle::Handle;
use crate::scope::Scope;
use crate::storage::use_storage;

/// A typed value in the persistent scope, written behind the scenes.
///
/// The signal is the source of truth and the file is the durability: writing the
/// other way round (file first, signal mirrors) is what makes a slow disk a slow
/// UI, and it is why `store` and `use_signal` are separate crates joined by one
/// call.
pub fn use_stored<T>(key: impl Into<String>, default: T) -> Signal<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    use_scoped(Scope::Persistent, key, default)
}

/// A typed value in `scope`.
pub fn use_scoped<T>(scope: Scope, key: impl Into<String>, default: T) -> Signal<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    scoped_in(Handle::root(use_storage(scope)), key.into(), default)
}

/// [`use_scoped`] against a key space rather than a scope: the storage is
/// already resolved, and its prefix is already decided.
pub(crate) fn scoped_in<T>(handle: Handle, key: String, default: T) -> Signal<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    // Absent and unreadable both leave the default in the signal, and only one of
    // them is ordinary: a stored value this process may not read is a warning, not
    // a reason to pretend the key was never set.
    let initial = match handle.read(&key) {
        Ok(Some(bytes)) => serde_json::from_slice::<T>(&bytes).unwrap_or(default),
        Ok(None) => default,
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", key = %key, %error, "store: falling back to the default");
            default
        }
    };
    let value = use_signal(initial);

    // Every write re-serializes and enqueues. The queue coalesces, so a slider
    // dragged across its range writes once per window, not once per frame.
    //
    // Registered inside an effect, not straight from the body: `watch` adds a
    // subscriber per call, so arming it per build would stack one writer per
    // rebuild for as long as the view lives.
    let watched_key = key.clone();
    let watched_handle = handle.clone();
    use_effect(move || {
        let key = watched_key.clone();
        let handle = watched_handle.clone();
        value.watch(move |current: &T| match serde_json::to_vec(current) {
            Ok(bytes) => handle.write(&key, bytes),
            Err(error) => tracing::warn!(
                target: "riode::toolkit",
                key = key.as_str(),
                "store: value did not serialize: {error}"
            ),
        });
        Box::new(|| {}) as Teardown
    });

    value
}

/// A cache entry with a lifetime.
#[derive(Clone)]
pub struct Cached<T: Clone + 'static> {
    value: Signal<Option<T>>,
    stored_at: Signal<Option<u64>>,
    handle: Handle,
    key: String,
    ttl: Duration,
}

impl<T> Cached<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    /// The value, `None` when absent or expired.
    pub fn get(&self) -> Option<T> {
        self.value.get()
    }

    /// The value as a signal.
    pub fn signal(&self) -> Signal<Option<T>> {
        self.value
    }

    /// Stores a value and stamps it.
    pub fn store(&self, value: T) {
        let now = now_secs();
        let envelope = Envelope {
            stored_at: now,
            value: &value,
        };
        match serde_json::to_vec(&envelope) {
            Ok(bytes) => self.handle.write(&self.key, bytes),
            Err(error) => tracing::warn!(
                target: "riode::toolkit",
                key = self.key.as_str(),
                "cache: value did not serialize: {error}"
            ),
        }
        self.value.set(Some(value));
        self.stored_at.set(Some(now));
    }

    /// Drops the entry.
    pub fn invalidate(&self) {
        self.handle.remove(&self.key);
        self.value.set(None);
        self.stored_at.set(None);
    }

    /// The lifetime this entry is kept for.
    pub fn ttl(&self) -> Duration {
        self.ttl
    }
}

#[derive(serde::Serialize)]
struct Envelope<'a, T> {
    stored_at: u64,
    value: &'a T,
}

#[derive(serde::Deserialize)]
struct StoredEnvelope<T> {
    stored_at: u64,
    value: T,
}

/// A cache entry with a lifetime: absent after `ttl`, never authoritative.
pub fn use_cached<T>(key: impl Into<String>, ttl: Duration) -> Cached<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    cached_in(Handle::root(use_storage(Scope::Cache)), key.into(), ttl)
}

/// [`use_cached`] against a key space rather than a scope.
pub(crate) fn cached_in<T>(handle: Handle, key: String, ttl: Duration) -> Cached<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    let loaded = match handle.read(&key) {
        Ok(Some(bytes)) => serde_json::from_slice::<StoredEnvelope<T>>(&bytes).ok(),
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", key = %key, %error, "store: cache entry unreadable");
            None
        }
    };

    let (value, stored_at) = match loaded {
        Some(envelope) if now_secs().saturating_sub(envelope.stored_at) <= ttl.as_secs() => {
            (Some(envelope.value), Some(envelope.stored_at))
        }
        _ => (None, None),
    };

    let value = use_signal(value);
    let stored_at = use_signal(stored_at);
    let cached = Cached {
        value,
        stored_at,
        handle,
        key,
        ttl,
    };

    // Expiry is observed on a tick rather than computed at read time: a signal
    // read cannot return "expired", and a poll is honest about the cost.
    let expiry = cached.clone();
    use_interval_once(1.0, move || {
        if let Some(stamp) = expiry.stored_at.get() {
            if now_secs().saturating_sub(stamp) > ttl.as_secs() {
                expiry.invalidate();
            }
        }
    });

    cached
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}
