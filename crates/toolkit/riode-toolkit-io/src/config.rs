// Responsibility: A typed JSON config file — reactive reads, atomic write-back.

use crate::file_text::read_text;
use crate::file_view::FileView;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Bridge, BridgeSender, Latest};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use serde::de::DeserializeOwned;
use serde::Serialize;

/// A typed JSON config file: the `JsonAdapter` pattern, typed.
///
/// The config's current value is a signal; writes go back to disk atomically
/// (through [`FileView::write`]). External edits land live via a mtime watcher
/// on a backend thread; a parse failure keeps the last good value and reports
/// the error — the config never becomes unreadable state. The watcher runs for
/// exactly as long as the config is held: the last handle's drop stops it, within
/// one tick.
#[derive(Clone)]
pub struct JsonConfig<T: DeserializeOwned + Serialize + Clone + 'static> {
    file: FileView,
    value: Signal<T>,
    error: Signal<Option<String>>,
    types: PhantomData<fn() -> T>,
    /// Kept alive: the bridge is the pipe between the watcher and these signals.
    bridge: Bridge<WatchEvent>,
    /// Which lifetime the watcher thread answers to: the last clone's. Held for
    /// its drop, never read — an `Option` here would make two states where there
    /// is one, and reading it would be a way to ask a question nobody asks.
    _watching: Watching,
}

/// How often the watcher looks at the file's mtime, and how long a dropped
/// config's thread can outlive it. Named because both are now a contract rather
/// than a literal in the middle of a loop.
const WATCH_TICK: Duration = Duration::from_millis(500);

/// The watcher thread's lifetime, owned by the config rather than forgotten.
///
/// `open` used to spawn a thread that looped forever: nothing stopped it, so
/// every config a process opened and dropped left one more thread polling a file
/// nobody read, holding the slot and the sender with it. The flag is shared by
/// clones, so the watcher stops when the **last** handle to the config goes —
/// which is the moment the value it feeds can no longer be observed.
struct Watching {
    stop: Arc<AtomicBool>,
    /// How many handles to the config are alive. Counted here rather than read
    /// off `Arc::strong_count`, because the thread holds the flag too — and a
    /// count that includes the thing waiting to be told is a count that never
    /// reaches zero.
    claims: Arc<AtomicUsize>,
}

impl Clone for Watching {
    fn clone(&self) -> Self {
        self.claims.fetch_add(1, Ordering::Relaxed);
        Self {
            stop: Arc::clone(&self.stop),
            claims: Arc::clone(&self.claims),
        }
    }
}

impl Watching {
    fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            claims: Arc::new(AtomicUsize::new(1)),
        }
    }

    /// The flag alone, for the thread: a bare `Arc<AtomicBool>` is not a claim,
    /// so the watcher cannot hold its own lifetime open.
    fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

}

/// Whether a watcher holding `stop` should keep polling.
///
/// A free function because the thread is not a claim: it reads the flag without
/// counting as a handle, which is what lets the last config drop stop it.
fn keep_going(stop: &AtomicBool) -> bool {
    !stop.load(Ordering::Acquire)
}

impl Drop for Watching {
    fn drop(&mut self) {
        if self.claims.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.stop.store(true, Ordering::Release);
        }
    }
}

/// A wake-up for the reactive side; the text itself travels through the slot.
enum WatchEvent {
    /// Something was offered and nothing is draining yet.
    Changed,
}

/// Offers `text` for the next drain, emitting the wake-up only when this offer
/// is the one that starts one — so N edits before a pump cost one event and one
/// held copy, not N of each.
fn announce(pending: &Latest<String>, sender: &BridgeSender<WatchEvent>, text: String) {
    if pending.offer(text) {
        sender.emit(WatchEvent::Changed);
    }
}

impl<T: DeserializeOwned + Serialize + Clone + 'static> JsonConfig<T> {
    /// Opens (or starts with `default` when absent) a JSON config at `path`.
    ///
    /// The file is created on the first write, not on open — opening never
    /// dirties a config dir.
    pub fn open(runtime: Rc<RefCell<ReactiveRuntime>>, path: impl Into<PathBuf>, default: T) -> Self {
        let path = path.into();
        let file = FileView::read(Rc::clone(&runtime), &path);
        let initial = Self::parse(&file).unwrap_or(default);
        let value = Signal::new(Rc::clone(&runtime), initial);
        let error = file.error();
        let (bridge, sender) = Bridge::channel();
        // The watcher offers text into one slot and emits one `Changed` per
        // drain, so a burst of edits is superseded in place: the queue never
        // holds a copy per edit, and the thread can never build a backlog the
        // host has to catch up on.
        let pending: Latest<String> = Latest::new();
        let apply = {
            let (value, error, pending) = (value, error, pending.clone());
            move |_: &WatchEvent| {
                // Draining to empty is what clears the in-flight flag, so this
                // loop is both how a parse happens and how the next edit is
                // allowed to announce itself.
                while let Some(text) = pending.take() {
                    match serde_json::from_str::<T>(&text) {
                        Ok(parsed) => {
                            value.set(parsed);
                            error.set(None);
                        }
                        Err(e) => {
                            tracing::warn!(target: "riode::toolkit", "config parse: {e}");
                            error.set(Some(format!("parse: {e}")));
                        }
                    }
                }
            }
        };
        bridge.on_event(apply);
        let watch_path = path.clone();
        // The mtime baseline is captured synchronously, on this thread, before
        // the watcher starts: a write that lands before the thread's first
        // tick must still be seen as a change (a baseline taken inside the
        // thread would race the very edit it is meant to catch).
        let mut state = WatchState::initial(&path);
        let offered = pending.clone();
        let watching = Watching::new();
        let stop = watching.flag();
        thread::spawn(move || {
            // Initial load: the file's content at open time. `FileView::read`
            // lands on a different bridge, and the mtime watcher fires only on
            // a change — without this read a config that exists on disk would
            // never be parsed and `value` would stay `default` forever.
            if let Ok(text) = read_text(&watch_path) {
                announce(&offered, &sender, text);
            }
            loop {
                thread::sleep(WATCH_TICK);
                if !keep_going(&stop) {
                    return;
                }
                if let Some(text) = state.reload_if_changed(&watch_path) {
                    announce(&offered, &sender, text);
                }
            }
        });
        Self {
            file,
            value,
            error,
            types: PhantomData,
            bridge,
            // The thread holds a clone; this one is the config's own claim, so
            // the flag is set when the app drops the config, not here.
            _watching: watching,
        }
    }

    /// The config's current value.
    pub fn value(&self) -> Signal<T> {
        self.value
    }

    /// The last parse/write failure, if any (cleared on the next good value).
    pub fn error(&self) -> Signal<Option<String>> {
        self.error
    }

    /// Writes the config back atomically.
    pub fn set(&self, value: T) -> Result<(), std::io::Error> {
        let text = serde_json::to_string_pretty(&value)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.file.write(&text)?;
        self.value.set(value);
        self.error.set(None);
        Ok(())
    }

    /// Drains watcher events into the signals (host-paced; see `Process::pump`).
    pub fn pump(&self) -> usize {
        self.bridge.pump()
    }

    /// The backing file, for path queries.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    fn parse(file: &FileView) -> Option<T> {
        let text = file.contents().get()?;
        match serde_json::from_str::<T>(&text) {
            Ok(value) => Some(value),
            Err(e) => {
                tracing::warn!(target: "riode::toolkit", "config parse: {e}");
                None
            }
        }
    }
}

/// The mtime state of the watched file; reloads only on change.
struct WatchState {
    last_modified: Option<std::time::SystemTime>,
}

impl WatchState {
    fn initial(path: &Path) -> Self {
        Self {
            last_modified: std::fs::metadata(path).and_then(|m| m.modified()).ok(),
        }
    }

    fn reload_if_changed(&mut self, path: &Path) -> Option<String> {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if modified == self.last_modified {
            return None;
        }
        let text = std::fs::read_to_string(path).ok()?;
        self.last_modified = modified;
        Some(text)
    }
}

#[cfg(test)]
mod watching_tests {
    use super::{keep_going, Watching};

    #[test]
    fn a_shared_claim_does_not_stop_until_the_last_handle_goes() {
        let first = Watching::new();
        let second = first.clone();
        assert!(keep_going(&first.stop) && keep_going(&second.stop));

        drop(second);
        assert!(
            keep_going(&first.stop),
            "a clone is a reader: the watcher must not stop while one is alive"
        );

        drop(first);
        let observer = Watching::new();
        assert!(keep_going(&observer.stop), "a fresh claim starts live");
    }

    #[test]
    fn the_last_drop_is_what_sets_the_flag() {
        let claim = Watching::new();
        let flag = claim.stop.clone();
        assert!(!flag.load(std::sync::atomic::Ordering::Acquire));
        drop(claim);
        assert!(
            flag.load(std::sync::atomic::Ordering::Acquire),
            "dropping the last handle must tell the watcher to stop"
        );
    }
}
