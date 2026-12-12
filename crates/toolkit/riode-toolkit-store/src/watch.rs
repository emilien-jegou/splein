// Responsibility: A key kept in step with its file, for the edit that happens while the app is running.

// The store's own writes are write-behind: the signal is the source of truth and the file catches up. This
// is the other direction, and it only exists because a file in a scope is a file a person can open — a
// settings page saved by `$EDITOR`, a value another shell wrote, a config deployed underneath a running bar.
// Without it the app shows what it read at launch until it restarts.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{use_interval_once, MtimeWatch};
use serde::de::DeserializeOwned;

use crate::storage::Storage;

/// How often a watched key looks at its file.
///
/// A stat, not a read: cheap enough to do once a second per watched key, and slow enough that no frame ever
/// pays for it. `notify`/inotify would be the instant answer and is a dependency plus a watcher thread plus a
/// per-platform story; a scope has a handful of watched keys, and a second of staleness on a file somebody
/// edited by hand is not a latency anyone can perceive.
pub const POLL: Duration = Duration::from_secs(1);

/// One key, watched through its file.
///
/// `poll` is the whole mechanism and it is public on purpose: a test drives it, and a caller with its own
/// ticker (a devtools panel, a file-drop handler) drives it too. [`use_watched`] is the sugar for the usual
/// case.
pub struct Watched {
    path: PathBuf,
    key: String,
    storage: Rc<Storage>,
    watch: MtimeWatch,
}

impl Watched {
    /// Starts watching `key`'s file in `storage`.
    pub fn new(storage: Rc<Storage>, key: impl Into<String>) -> Self {
        let key = key.into();
        let path = storage.path_for(&key);
        let watch = MtimeWatch::initial(&path);
        Self {
            path,
            key,
            storage,
            watch,
        }
    }

    /// The key this watch answers for.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The file it watches.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The value, if the file changed since the last poll **and** parses.
    ///
    /// `None` is three different non-answers — nothing changed, the file is gone, the bytes are not this type —
    /// and each one has the same safe response: keep what the signal already holds. A deletion is *not*
    /// reported as a value: a file removed out of band is a key the app may re-write, not a key that became
    /// empty.
    pub fn poll<T: DeserializeOwned>(&mut self) -> Option<T> {
        // `reload_if_changed` rebases so a deletion does not spin; the bytes it hands back are the file's
        // text, which we parse rather than reading the file twice.
        let text = self.watch.reload_if_changed(&self.path)?;
        match serde_json::from_str::<T>(&text) {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!(
                    target: "riode::toolkit",
                    key = self.key.as_str(),
                    path = %self.path.display(),
                    %error,
                    "an externally edited key did not parse; the signal keeps what it had"
                );
                None
            }
        }
    }

    /// Forgets the baseline, so our own write is not read back as somebody else's edit.
    pub fn rebase(&mut self) {
        self.watch.rebase(&self.path);
    }

    /// The handle's storage, for a caller that wants to write the change back.
    pub fn storage(&self) -> &Rc<Storage> {
        &self.storage
    }
}

/// A stored value that picks up edits made while the app is running.
///
/// The usual {@link crate::use_stored} plus one second of watching: the value it returns is the same signal,
/// so nothing else in the view changes. Reads on mount are `use_stored`'s; this only adds "and again when the
/// file moves underneath you".
///
/// ```rust,no_run
/// use riode_toolkit_store::{Scope, use_watched};
///
/// let volume = use_watched::<f32>("audio.volume", 0.8, Scope::Persistent);
/// ```
pub fn use_watched<T>(key: impl Into<String>, default: T, scope: crate::scope::Scope) -> Signal<T>
where
    T: Clone + serde::Serialize + DeserializeOwned + 'static,
{
    let storage = crate::storage::use_storage(scope);
    let key = key.into();
    let signal = crate::value::use_scoped(scope, key.clone(), default);
    // The watch lives in the ticker's closure, which is a `Fn`: a mutex rather than a captured `mut`, because
    // the ticker owns it and the hook body must not hold it across frames.
    let watched = Rc::new(std::cell::RefCell::new(Watched::new(Rc::clone(&storage), key)));
    let polled = Rc::clone(&watched);
    use_interval_once(POLL.as_secs_f32(), move || {
        if let Some(value) = polled.borrow_mut().poll::<T>() {
            signal.set(value);
        }
    });
    signal
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
