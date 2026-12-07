// Responsibility: use_record — a typed record with a schema version and a migration chain.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::use_cell;

use crate::handle::Handle;
use crate::scope::Scope;
use crate::storage::use_storage;

/// One migration step: the old payload as JSON, the next one as JSON.
///
/// JSON in and out rather than typed old structs, because a migration usually
/// outlives the struct it came from — keeping `PrefsV1` around just to migrate
/// it is the tax this avoids.
pub type Migration = Box<dyn Fn(serde_json::Value) -> Result<serde_json::Value, String>>;

#[derive(Serialize, Deserialize)]
struct Envelope {
    version: u32,
    value: serde_json::Value,
}

/// A record's builder.
pub struct UseRecord<T: Clone + 'static> {
    handle: Handle,
    key: String,
    version: u32,
    default: Option<Box<dyn FnOnce() -> T>>,
    migrations: Vec<(u32, Migration)>,
}

/// Opens a typed record at `key`, in the app's own key space.
pub fn use_record<T: Clone + 'static>(key: impl Into<String>) -> UseRecord<T> {
    record_in(Handle::root(use_storage(Scope::Persistent)), key.into())
}

/// Opens a typed record in an already-resolved key space — what a
/// [`crate::Namespace`] hands over.
pub(crate) fn record_in<T: Clone + 'static>(handle: Handle, key: String) -> UseRecord<T> {
    UseRecord {
        handle,
        key,
        version: 1,
        default: None,
        migrations: Vec::new(),
    }
}

impl<T: Clone + 'static> UseRecord<T> {
    /// The schema version this binary writes.
    pub fn version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    /// What to use when nothing is stored. Lazy: not built when the file loads.
    pub fn default(mut self, make: impl FnOnce() -> T + 'static) -> Self {
        self.default = Some(Box::new(make));
        self
    }

    /// How to bring a payload from `from` to `from + 1`.
    pub fn migrate(
        mut self,
        from: u32,
        migration: impl Fn(serde_json::Value) -> Result<serde_json::Value, String> + 'static,
    ) -> Self {
        self.migrations.push((from, Box::new(migration)));
        self
    }
}

impl<T> UseRecord<T>
where
    T: Serialize + DeserializeOwned + Clone + Default + 'static,
{
    /// Reads the record, migrating it to the current version.
    pub fn call(mut self) -> Record<T> {
        // The read is a first-build fact, not a per-build one. A rebuild that re-read would pay a
        // file read plus every migration step for a value that cannot have changed since, and it
        // would race the write-behind this record's own signal queued — `use_persist` guards the
        // same read behind the same flag. The signals are what survives a rebuild, so the
        // placeholder a later build passes in is ignored by them.
        let loaded = use_cell(|| false);
        let first_build = !*loaded.borrow();
        *loaded.borrow_mut() = true;

        let (value, error) = if first_build {
            let mut fallback = self.default.take();
            match load(&self.handle, &self.key, self.version, &self.migrations) {
                Ok(Some(value)) => (value, None),
                Ok(None) => (fallback.take().map(|make| make()).unwrap_or_default(), None),
                Err(failure) => {
                    // A record that cannot be read must not be overwritten: the
                    // user's data stays on disk until they write deliberately.
                    tracing::warn!(target: "riode::toolkit", key = self.key.as_str(), "store: {failure}");
                    (
                        fallback.take().map(|make| make()).unwrap_or_default(),
                        Some(failure),
                    )
                }
            }
        } else {
            (T::default(), None)
        };

        let value = use_signal(value);
        let error = use_signal(error);

        let keyed = self.key.clone();
        let version = self.version;
        let sink = self.handle.clone();
        // In an effect, so a rebuild re-arms one subscriber instead of adding
        // another (see `use_stored`).
        use_effect(move || {
            let sink = sink.clone();
            let keyed = keyed.clone();
            value.watch(move |current: &T| {
                let Ok(payload) = serde_json::to_value(current) else {
                    return;
                };
                let envelope = Envelope {
                    version,
                    value: payload,
                };
                match serde_json::to_vec(&envelope) {
                    Ok(bytes) => sink.write(&keyed, bytes),
                    Err(failure) => tracing::warn!(
                        target: "riode::toolkit",
                        key = keyed.as_str(),
                        "store: record did not serialize: {failure}"
                    ),
                }
            });
            Box::new(|| {}) as Teardown
        });

        Record {
            value,
            error,
            handle: self.handle,
            key: self.key,
            version: self.version,
        }
    }
}

/// A typed record backed by the persistent scope.
#[derive(Clone)]
pub struct Record<T: Clone + 'static> {
    value: Signal<T>,
    error: Signal<Option<String>>,
    handle: Handle,
    key: String,
    version: u32,
}

impl<T> Record<T>
where
    T: Clone + 'static,
{
    /// The current value.
    pub fn get(&self) -> T {
        self.value.get()
    }

    /// The value as a signal.
    pub fn signal(&self) -> Signal<T> {
        self.value
    }

    /// Why the record failed to load, if it did.
    pub fn error(&self) -> Signal<Option<String>> {
        self.error
    }

    /// The version this record was read at.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The key it is stored under.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Writes everything the store has queued, now.
    pub fn flush(&self) -> usize {
        self.handle.flush()
    }
}

impl<T> Record<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    /// Replaces the value.
    pub fn set(&self, next: T) {
        self.value.set(next);
    }

    /// Mutates the value in place.
    pub fn update(&self, edit: impl FnOnce(&mut T)) {
        self.value.update(edit);
    }
}

/// Reads, migrates and decodes a record, or explains why not.
fn load<T>(
    handle: &Handle,
    key: &str,
    target: u32,
    migrations: &[(u32, Migration)],
) -> Result<Option<T>, String>
where
    T: DeserializeOwned,
{
    let Some(bytes) = handle.read(key).map_err(|error| format!("read: {error}"))? else {
        return Ok(None);
    };
    let envelope: Envelope = serde_json::from_slice(&bytes).map_err(|e| format!("parse: {e}"))?;

    // A payload from a newer binary is refused rather than downgraded: silently
    // rewriting it is how a settings pane eats a config.
    if envelope.version > target {
        return Err(format!(
            "stored version {} is newer than this build's {target}",
            envelope.version
        ));
    }

    let mut version = envelope.version;
    let mut payload = envelope.value;
    while version < target {
        let Some((_, migration)) = migrations.iter().find(|(from, _)| *from == version) else {
            return Err(format!("no migration from version {version}"));
        };
        payload = migration(payload).map_err(|e| format!("migration from {version}: {e}"))?;
        version += 1;
    }

    serde_json::from_value(payload)
        .map(Some)
        .map_err(|e| format!("decode: {e}"))
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod record_tests;
