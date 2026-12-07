// Responsibility: use_persist — the one-line join between a signal and a scope.

use std::rc::Rc;

use serde::de::DeserializeOwned;
use serde::Serialize;

use riode_core::reactive::hooks::{use_effect, Teardown};use riode_core::reactive::signal::Signal;
use riode_toolkit_common::use_cell;

use crate::handle::Handle;
use crate::scope::Scope;
use crate::storage::{use_storage, Storage};

/// Attaches durability to an existing signal: on first call the stored value
/// (if any) is loaded INTO the signal — the signal keeps ownership, the store
/// keeps the durability. Every later write to the signal is enqueued behind
/// the scope's coalescing queue.
///
/// This is the join the two-crate split exists for: `use_signal` owns the
/// value, `tk-store` owns the durability, and nothing forces the store to
/// become the source of truth (which is how a slow disk becomes a slow UI).
pub fn use_persist<T>(
    signal: Signal<T>,
    scope: Scope,
    key: impl Into<String>,
) -> Signal<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    persist_in(Handle::root(use_storage(scope)), signal, key.into())
}

/// The join against an explicit storage — the hook's testable core.
pub fn persist_with<T>(
    signal: Signal<T>,
    storage: Rc<Storage>,
    key: impl Into<String>,
) -> Signal<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    persist_in(Handle::root(storage), signal, key.into())
}

/// The join against a key space rather than a scope: the storage is already
/// resolved and its prefix already decided.
pub(crate) fn persist_in<T>(handle: Handle, signal: Signal<T>, key: String) -> Signal<T>
where
    T: Serialize + DeserializeOwned + Clone + 'static,
{
    // The load is a first-attempt fact, not a per-rebuild one: a rebuild that
    // re-read the file would overwrite edits the signal made after its last
    // read but before the coalescing flusher landed them on disk.
    let loaded = use_cell(|| false);
    if !*loaded.borrow() {
        *loaded.borrow_mut() = true;
        match handle.read(&key) {
            Ok(Some(bytes)) => {
                if let Ok(stored) = serde_json::from_slice::<T>(&bytes) {
                    signal.set(stored);
                }
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(
                    target: "riode::toolkit",
                    key = %key,
                    %error,
                    "store: persisted value unreadable; keeping the in-memory one"
                );
            }
        }
    }
    use_effect(move || {
        let handle = handle.clone();
        let key = key.clone();
        signal.watch(move |current: &T| write_behind(&handle, &key, current));
        Box::new(|| {}) as Teardown
    });
    signal
}

fn write_behind<T: Serialize>(handle: &Handle, key: &str, value: &T) {
    match serde_json::to_vec(value) {
        Ok(bytes) => handle.write(key, bytes),
        Err(error) => tracing::warn!(
            target: "riode::toolkit",
            key,
            "store: value did not serialize: {error}"
        ),
    }
}#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::hooks::use_signal;
    use riode_core::reactive::{ambient_guard, ReactiveRuntime};
    use std::cell::RefCell;
    use std::path::PathBuf;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    fn shared_store(tag: &str) -> (PathBuf, Rc<Storage>) {
        let dir = std::env::temp_dir().join(format!(
            "riode-persist-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        let storage = Rc::new(Storage::open(dir.clone(), Scope::Session));
        (dir, storage)
    }

    #[test]
    fn a_stored_value_loads_into_the_signal() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let (dir, storage) = shared_store("basic");
        let cx = riode_core::reactive::hooks::Cx::new(Rc::clone(&rt));
        let (persisted, again) = cx.enter_keyed("persist", move || {
            let signal = Signal::new(Rc::clone(&rt), String::new());
            let persisted = persist_with(signal, storage.clone(), "launcher.filter");
            assert_eq!(persisted.get(), "");
            persisted.set("firefox".to_string());
            storage.flush(); // the coalescer needs the flush to hit the disk
            // fresh storage over the same dir reads what landed on disk
            let reopened = Rc::new(Storage::open(dir, Scope::Session));
            let again = persist_with(
                Signal::new(Rc::clone(&rt), String::new()),
                reopened,
                "launcher.filter",
            );
            (persisted, again)
        });
        assert_eq!(again.get(), "firefox");
        assert_eq!(persisted.get(), "firefox");
    }

    #[test]
    fn a_non_serializable_stored_value_falls_back_to_the_signal() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let (dir, storage) = shared_store("garbage");
        std::fs::write(dir.join("junk.json"), b"not json").expect("write");
        let cx = riode_core::reactive::hooks::Cx::new(Rc::clone(&rt));
        let again = cx.enter_keyed("persist", move || {
            persist_with(Signal::new(Rc::clone(&rt), "kept".to_string()), storage, "junk")
        });
        assert_eq!(again.get(), "kept");
    }

    #[test]
    fn a_rebuild_does_not_reload_the_file_over_a_fresh_edit() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let (dir, storage) = shared_store("rebuild");
        std::fs::write(dir.join("filter.json"), b"\"old\"").expect("write");
        let cx = riode_core::reactive::hooks::Cx::new(Rc::clone(&rt));

        let build = {
            let storage = Rc::clone(&storage);
            move || {
                // Recalled across rebuilds, the way `use_persist`'s caller
                // holds its signal.
                let signal = use_signal(String::new());
                persist_with(signal, Rc::clone(&storage), "filter")
            }
        };
        let persisted = cx.enter_keyed("persist", build.clone());
        assert_eq!(persisted.get(), "old");

        // An edit that may not have reached the disk yet (the flusher
        // coalesces)...
        persisted.set("new".to_string());

        // ...must survive a rebuild: the stored value loads once, not per build.
        let again = cx.enter_keyed("persist", build);
        assert_eq!(again.get(), "new");

        // And the edit still lands on disk.
        storage.flush();
        assert_eq!(
            storage.read("filter").expect("read").as_deref(),
            Some(&b"\"new\""[..]),
            "the edit must still land on disk"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
