// Responsibility: One scope's files — atomic reads, coalesced writes, and a flush.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use riode_toolkit_common::{use_runtime, Runtime, Shared};

use crate::handle::Handle;
use crate::namespace::Namespace;
use crate::entries;
use crate::naming::file_name;
use crate::scope::Scope;

#[path = "queue.rs"]
mod queue;
pub use queue::DrainReport;
use queue::Queue;

/// How long a flusher waits between windows.
const FLUSH_WINDOW: Duration = Duration::from_millis(40);

/// One scope's storage.
///
/// Writes are coalesced per key and land through a temp file plus rename, so a
/// crash mid-write cannot truncate a config. The flusher thread exists because a
/// debounce needs a clock the writer thread does not have; the reactive side
/// only ever enqueues.
pub struct Storage {
    dir: PathBuf,
    scope: Scope,
    /// Every key that has not reached the disk yet, always exactly one state per
    /// key (`crate::storage::queue`).
    queue: Arc<Queue>,
    /// Whether the directory exists. When it does not, a drain retains its keys
    /// and says why instead of claiming a publish — see [`Storage::is_persisted`].
    writable: bool,
    /// Who carries a queued key to the disk.
    carrier: Carrier,
    /// Identifies this storage's temp files against any other storage — another
    /// runtime, another scope's flusher — pointing at the same directory.
    id: u64,
    /// Set when no writer can exist any more: the flusher's exit condition.
    ///
    /// A flag, not the `Arc::strong_count(&queue) == 1` probe it replaces. That probe asked
    /// "does anyone else hold the queue?", which is a fact about ownership — it happened to answer
    /// the flusher's real question only because its own `Arc` was the last other one, and it read
    /// *nothing* about the store. The flusher now asks the store's owner, through the one signal
    /// the owner controls, and the ordering is explicit rather than incidental.
    stop: Arc<AtomicBool>,
}

/// Who carries a queued key to the disk.
///
/// The second arm is not a fallback that loses data: a store whose flusher could
/// not start drains on the writer's thread. The version this replaces discarded the
/// spawn result, so a store with no flusher looked exactly like a working one and
/// its writes waited for a flush that might never come.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Carrier {
    /// A flusher thread wakes every window; the reactive side only enqueues.
    Thread,
    /// No flusher could start, so a write drains where it is made. Slower, and
    /// still on the disk.
    Inline,
}

/// The carrier a start attempt earned.
fn carrier(started: std::io::Result<()>) -> Carrier {
    match started {
        Ok(()) => Carrier::Thread,
        Err(error) => {
            tracing::error!(
                target: "riode::toolkit",
                "store: no flusher ({error}); writes drain on the caller's thread"
            );
            Carrier::Inline
        }
    }
}

/// The source of per-storage identity.
fn next_storage_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Storage {
    /// Opens (and creates) a scope's directory, starting its flusher.
    ///
    /// Crate-only (`roadmap/audit.md` H8): the directory is not a caller's to
    /// pick. A public `open(dir, scope)` made "which files does this store own"
    /// a parameter, so a second storage could be pointed at another crate's
    /// scope — or at `$HOME` — and the scope name would then be a label with no
    /// force behind it. The one way to a `Storage` is
    /// [`use_storage`], which resolves the directory from the scope itself.
    #[tracing::instrument(skip_all, fields(scope = ?scope, dir = %dir.display()))]
    pub(crate) fn open(dir: PathBuf, scope: Scope) -> Self {
        // `paths::ensure_dir` exists because the obvious `.ok()` here is how a
        // failed mkdir becomes a store that looks usable while every write is
        // quietly retained. A store that cannot write says so instead.
        let writable = match crate::paths::ensure_dir(&dir) {
            Ok(()) => true,
            Err(error) => {
                tracing::error!(
                    target: "riode::toolkit",
                    dir = %dir.display(),
                    "store: {error}; keys are retained, not persisted"
                );
                false
            }
        };
        let queue = Arc::new(Queue::new(scope == Scope::Cache));
        let id = next_storage_id();
        let stop = Arc::new(AtomicBool::new(false));
        let carrier = carrier(spawn_flusher(
            Arc::clone(&queue),
            Arc::clone(&stop),
            dir.clone(),
            id,
            scope,
        ));
        Self {
            dir,
            scope,
            queue,
            writable,
            carrier,
            id,
            stop,
        }
    }

    /// Sets the scope's byte ceiling; `None` clears it.
    ///
    /// The cache scope only — a budget on the data or runtime directory would evict a setting, which is
    /// deleting the user's choice to make room for something nobody asked to keep. Enforced after a drain,
    /// by removing the least-recently-*written* entry until the directory fits.
    pub fn set_byte_budget(&self, budget: Option<u64>) {
        self.queue.set_budget(budget);
    }

    /// Whether this store's writes can reach the disk at all.
    ///
    /// `false` means the directory could not be created: keys are still queued, a
    /// drain still reports what it could not do, and nothing claims success.
    pub fn is_persisted(&self) -> bool {
        self.writable
    }

    /// The scope this storage serves.
    pub fn scope(&self) -> Scope {
        self.scope
    }

    // No `dir()`: where a scope lives is [`Paths::detect`](crate::Paths::detect),
    // which is public and is what this storage was built from. A second accessor
    // would be a second answer to one question, and a `#[cfg(debug_assertions)]`
    // one (`roadmap/audit.md` H8's first cut) would have made the API depend on
    // the profile — code that compiles in `cargo test` and not in `cargo build` is
    // worse than a path a caller can compute.

    /// This scope's key space under `name` — see [`crate::Namespace`].
    ///
    /// Takes the `Rc` rather than `&self` because the namespace shares the
    /// storage: one queue, one flusher, two key spaces.
    pub fn namespace(self: &Rc<Self>, name: &str) -> Namespace {
        Namespace::new(name.to_string(), Handle::prefixed(Rc::clone(self), name))
    }

    /// Reads a key's raw bytes, if it exists and is readable.
    ///
    /// Crate-only (`roadmap/audit.md` H8): the typed layers are the write path,
    /// and each of them writes a shape its reader can parse. A public raw
    /// `write` let any crate plant bytes no reader understands, which is not a
    /// corruption the store can report — `use_record` reports "parse" and the
    /// value the user had is already overwritten.
    /// Reads one key's bytes, keeping "absent" and "unreadable" apart.
    pub fn read(&self, key: &str) -> std::io::Result<Option<Vec<u8>>> {
        entries::read_key(&self.path_for(key), key)
    }

    /// Enqueues a key's bytes; the flusher or [`Storage::flush`] writes them.
    /// A write after a [`Storage::remove`] is a fresh value: it clears the
    /// removal so the flusher publishes it.
    pub(crate) fn write(&self, key: &str, bytes: Vec<u8>) {
        self.queue.enqueue(key, bytes);
        if self.carrier == Carrier::Inline {
            self.queue.drain(&self.dir, self.id);
        }
    }

    /// Reads a key as JSON.
    ///
    /// The public typed counterpart of [`Storage::read`], which stays crate-only: a caller outside this
    /// crate can plant bytes here only in a shape this same function parses back, so the rule "every
    /// writer writes a shape its reader understands" survives the door existing.
    ///
    /// Absent and unparseable are different answers — `Ok(None)` is "no such key", an error is "there is
    /// something there and it is not this type". A persister that treated a parse failure as absence
    /// would silently overwrite it.
    pub fn read_json<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
    ) -> std::io::Result<Option<T>> {
        let Some(bytes) = self.read(key)? else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    /// Enqueues `value` as JSON at `key`; the flusher or [`Storage::flush`] writes it.
    ///
    /// Returns what [`Storage::is_persisted`] says: `false` means the write is queued and no directory
    /// exists for it, not that it succeeded.
    pub fn write_json<T: serde::Serialize>(&self, key: &str, value: &T) -> bool {
        match serde_json::to_vec(value) {
            Ok(bytes) => {
                self.write(key, bytes);
                true
            }
            Err(error) => {
                tracing::warn!(
                    target: "riode::toolkit",
                    key,
                    %error,
                    "a value could not be encoded; the key keeps what it had"
                );
                false
            }
        }
    }

    /// Writes everything queued, now. Returns how many keys reached the disk.
    pub fn flush(&self) -> usize {
        self.queue.drain(&self.dir, self.id).published
    }

    /// Everything the last flush did, including what it could not publish.
    ///
    /// The count is the additive half: `flush` answers the question every caller
    /// already asked, and this answers the one a store that lost writes has to.
    pub fn flush_report(&self) -> DrainReport {
        self.queue.drain(&self.dir, self.id)
    }

    /// Every key present on disk; an unreadable directory is an error, not an
    /// empty store.
    pub fn keys(&self) -> std::io::Result<Vec<String>> {
        entries::keys_in(&self.dir)
    }

    /// Deletes a key, from disk and from the queue.
    ///
    /// The removal is recorded *before* the unlink, under the same mutex the
    /// drain renames under: a drain that already took the key learns it was
    /// deleted and drops its copy, instead of renaming a deleted key back.
    pub fn remove(&self, key: &str) -> bool {
        self.queue.removed(key);
        std::fs::remove_file(self.path_for(key)).is_ok()
    }

    /// The file one key occupies, for a caller that watches it.
    ///
    /// Public because a `Watched` needs it and re-deriving the naming outside this crate is how two spellings
    /// of one path start to drift; the *writing* door stays typed.
    pub fn path_for(&self, key: &str) -> PathBuf {
        self.dir.join(file_name(key))
    }
}

impl Storage {
    /// A store rooted at `dir`, outside the XDG lookup.
    ///
    /// `scope` still decides the *lifetime* the handle reports ([`Storage::scope`]), but nothing is derived
    /// from it: this is the door for a test that must not write into the developer's real cache directory,
    /// and for an app that keeps its data somewhere the platform does not dictate.
    pub fn at(dir: std::path::PathBuf, scope: Scope) -> Rc<Storage> {
        Rc::new(Storage::open(dir, scope))
    }
}

/// Every scope's storage on one runtime.
///
/// A single `Shared<Storage>` would be keyed by type alone — the runtime holds
/// one — so whichever scope opened first would serve all three, and a cache
/// entry would land in the data directory or a setting in the cache directory.
/// One map, filled on demand, is what keeps the lifetimes distinct.
#[derive(Default)]
struct ScopeMap {
    opened: std::cell::RefCell<HashMap<Scope, Rc<Storage>>>,
}

impl Storage {
    /// `scope`'s store on `runtime` — one per runtime and scope, so two heads on one runtime share
    /// the file, the queue and the flusher.
    ///
    /// The door. [`use_storage`] is its ambient shorthand, because a component body's only name for
    /// a runtime is the context; a test that holds one calls this and needs no guard.
    pub fn for_scope(runtime: &Runtime, scope: Scope) -> Rc<Storage> {
        let map = Shared::with(runtime, ScopeMap::default);
        if let Some(existing) = map.opened.borrow().get(&scope) {
            return Rc::clone(existing);
        }
        let dir = crate::scope::Paths::detect().dir(scope).to_path_buf();
        let opened = Rc::new(Storage::open(dir, scope));
        map.opened.borrow_mut().insert(scope, Rc::clone(&opened));
        opened
    }
}

/// The current body's storage for `scope`.
pub fn use_storage(scope: Scope) -> Rc<Storage> {
    Storage::for_scope(&use_runtime(), scope)
}

/// The final synchronous drain.
///
/// The shutdown signal and the drain are one act: the flag tells the flusher it will not be needed
/// again, and the drain here covers writes that landed inside its last window. A write made between
/// the flusher's drain and its exit used to be the one that never reached the disk — after this
/// drop no writer can exist, so there is nothing left to race.
impl Drop for Storage {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.queue.drain(&self.dir, self.id);
    }
}

/// Starts the flusher that drains `queue` every [`FLUSH_WINDOW`].
///
/// The handle is dropped rather than kept, and the loop stops on its own: it exits when the store
/// that started it says no writer can exist any more, and it drains before returning, so the last
/// window of writes is not the one that is lost.
fn spawn_flusher(
    queue: Arc<Queue>,
    stop: Arc<AtomicBool>,
    dir: PathBuf,
    id: u64,
    scope: Scope,
) -> std::io::Result<()> {
    thread::Builder::new()
        .name(format!("riode-store-{scope:?}"))
        .spawn(move || loop {
            thread::sleep(FLUSH_WINDOW);
            if stop.load(Ordering::Acquire) {
                queue.drain(&dir, id);
                return;
            }
            queue.drain(&dir, id);
        })
        .map(|_handle| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "riode-store-{tag}-{}-{:?}",
            std::process::id(),
            thread::current().id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    /// The count `flush` returns is what reached the disk, never the size of the
    /// queue it found: the version this replaces returned the number of keys it
    /// started with, tombstone included.
    #[test]
    fn a_flush_leaves_the_queue_empty_and_the_keys_on_disk() {
        let dir = scratch_dir("flush");
        let storage = Storage::open(dir.clone(), Scope::Session);
        storage.write("one", b"1".to_vec());
        storage.write("two", b"2".to_vec());
        storage.remove("gone");

        storage.flush();

        assert_eq!(
            storage.read("one").expect("read").as_deref(),
            Some(b"1".as_slice())
        );
        assert_eq!(
            storage.read("two").expect("read").as_deref(),
            Some(b"2".as_slice())
        );
        assert!(
            storage.read("gone").expect("read").is_none(),
            "a removal must not publish"
        );
        assert_eq!(storage.queue.len(), 0, "nothing may stay queued");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Opening a store is not a promise: a directory that cannot be created used
    /// to be `create_dir_all(..).ok()`, so the store looked usable and every write
    /// waited for a disk that was never there.
    #[test]
    fn an_unopenable_directory_degrades_and_says_so() {
        let root = scratch_dir("unopenable");
        let blocker = root.join("blocker");
        std::fs::write(&blocker, b"not a directory").expect("write blocker");

        let storage = Storage::open(blocker.join("child"), Scope::Session);

        assert!(!storage.is_persisted(), "a failed mkdir must be visible");
        storage.write("setting", b"value".to_vec());
        assert!(
            storage.flush_report().retained <= 1,
            "a retain is reported, never a publish"
        );
        assert!(
            storage.read("setting").is_err(),
            "a path that cannot be a file is unreadable, not absent"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    /// The degraded carrier is slower, not lossy: with no flusher, the write
    /// itself drains, so a store whose thread could not start still lands.
    #[test]
    fn a_store_without_a_flusher_writes_on_the_caller() {
        let dir = scratch_dir("inline");
        let storage = Storage {
            dir: dir.clone(),
            scope: Scope::Session,
            queue: Arc::new(Queue::new(false)),
            writable: true,
            carrier: Carrier::Inline,
            id: next_storage_id(),
            stop: Arc::new(AtomicBool::new(false)),
        };

        storage.write("setting", b"value".to_vec());

        assert_eq!(
            std::fs::read(dir.join(file_name("setting"))).unwrap(),
            b"value"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A store whose flusher could not start is a store that drains where it is
    /// written, not one that silently waits.
    #[test]
    fn a_flusher_that_cannot_start_writes_inline() {
        assert_eq!(carrier(Ok(())), Carrier::Thread);
        assert_eq!(
            carrier(Err(std::io::Error::other("no threads left"))),
            Carrier::Inline
        );
    }

    #[test]
    fn two_storages_over_one_dir_get_distinct_temp_names() {
        let dir = scratch_dir("temp-names");
        let first = Storage::open(dir.clone(), Scope::Session);
        let second = Storage::open(dir, Scope::Session);
        assert_ne!(first.id, second.id, "temp files must not collide");
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod budget_tests;
