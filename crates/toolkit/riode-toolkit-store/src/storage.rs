// Responsibility: One scope's files — atomic reads, coalesced writes, and a flush.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use riode_toolkit_common::{use_runtime, Shared};

use crate::scope::Scope;

/// One scope's storage.
///
/// Writes are coalesced per key and land through a temp file plus rename, so a
/// crash mid-write cannot truncate a config. The flusher thread exists because a
/// debounce needs a clock the writer thread does not have; the reactive side
/// only ever enqueues.
pub struct Storage {
    dir: PathBuf,
    scope: Scope,
    pending: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    /// Keys removed while a drain may hold them. `remove` records the key under
    /// the same mutex the drain renames under, so a delete cannot lose to a
    /// write that was already on its way out.
    removed: Arc<Mutex<HashSet<String>>>,
    /// Identifies this storage's temp files against any other storage — another
    /// runtime, another scope's flusher — pointing at the same directory.
    id: u64,
}

/// The source of per-storage identity.
fn next_storage_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Storage {
    /// Opens (and creates) a scope's directory, starting its flusher.
    #[tracing::instrument(skip_all, fields(scope = ?scope, dir = %dir.display()))]
    pub fn open(dir: PathBuf, scope: Scope) -> Self {
        std::fs::create_dir_all(&dir).ok();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let removed = Arc::new(Mutex::new(HashSet::new()));
        let flushing = Arc::clone(&pending);
        let flushing_removed = Arc::clone(&removed);
        let thread_dir = dir.clone();
        let id = next_storage_id();
        thread::Builder::new()
            .name(format!("riode-store-{scope:?}"))
            .spawn(move || loop {
                thread::sleep(Duration::from_millis(40));
                drain(&flushing, &flushing_removed, &thread_dir, id);
                // Exit when the store is gone — but flush first: returning
                // straight from the sleep would drop the last window of writes,
                // which is exactly the "my setting did not stick" report.
                if Arc::strong_count(&flushing) == 1 {
                    return;
                }
            })
            .ok();
        Self {
            dir,
            scope,
            pending,
            removed,
            id,
        }
    }

    /// The scope this storage serves.
    pub fn scope(&self) -> Scope {
        self.scope
    }

    /// The directory backing it.
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// Reads a key's raw bytes, if it exists and is readable.
    pub fn read(&self, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path_for(key)).ok()
    }

    /// Enqueues a key's bytes; the flusher or [`Storage::flush`] writes them.
    /// A write after a [`Storage::remove`] is a fresh value: it clears the
    /// removal so the flusher publishes it.
    pub fn write(&self, key: &str, bytes: Vec<u8>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(key.to_string(), bytes);
        }
        if let Ok(mut removed) = self.removed.lock() {
            removed.remove(key);
        }
    }

    /// Writes everything queued, now. Returns how many keys landed.
    pub fn flush(&self) -> usize {
        drain(&self.pending, &self.removed, &self.dir, self.id)
    }

    /// Every key present on disk.
    pub fn keys(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let stem = name.strip_suffix(".json")?;
                decode(stem)
            })
            .collect()
    }

    /// Deletes a key, from disk and from the queue.
    ///
    /// The removal is recorded *before* the unlink, under the same mutex the
    /// drain renames under: a drain that already took the key learns it was
    /// deleted and drops its copy, instead of renaming a deleted key back.
    pub fn remove(&self, key: &str) -> bool {
        if let Ok(mut removed) = self.removed.lock() {
            removed.insert(key.to_string());
        }
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(key);
        }
        std::fs::remove_file(self.path_for(key)).is_ok()
    }

    fn path_for(&self, key: &str) -> PathBuf {
        self.dir.join(file_name(key))
    }
}

/// A monotonic counter, so every drain in this process gets its own temp names.
fn drain_stamp() -> u64 {
    use std::cell::Cell;
    thread_local! {
        static NEXT: Cell<u64> = const { Cell::new(0) };
    }
    NEXT.with(|next| {
        let value = next.get();
        next.set(value.wrapping_add(1));
        value
    })
}

/// A key's file name.
///
/// Percent-escaped, which the obvious sanitizer is not: folding every punctuation
/// mark to `_` maps `theme/accent`, `theme accent` and `theme?accent` onto one
/// file, so two stores silently overwrite each other. Escaping is injective *and*
/// reversible, so [`Storage::keys`] can still hand back the keys a caller stored,
/// and a key can never contain a path separator.
fn file_name(key: &str) -> String {
    format!("{}.json", encode(key))
}

/// Escapes everything outside `[A-Za-z0-9._-]` as `%XX`, byte by byte.
fn encode(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for byte in key.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(byte as char),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The inverse of [`encode`]. `None` for a file this store did not write.
fn decode(stem: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(stem.len());
    let mut rest = stem.as_bytes().iter().copied();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let hi = rest.next()?;
        let lo = rest.next()?;
        let pair = [hi, lo];
        let text = std::str::from_utf8(&pair).ok()?;
        bytes.push(u8::from_str_radix(text, 16).ok()?);
    }
    String::from_utf8(bytes).ok()
}

/// Writes everything queued into `dir`, atomically per key.
///
/// The temp file is written outside the locks (the slow part); the publish —
/// or the drop, when the key was removed in the meantime — happens under the
/// removal mutex, so a concurrent [`Storage::remove`] cannot be reordered
/// around a rename: either the tombstone lands first and the drain skips, or
/// the rename lands first and the remove's unlink deletes the file.
fn drain(
    pending: &Arc<Mutex<HashMap<String, Vec<u8>>>>,
    removed: &Arc<Mutex<HashSet<String>>>,
    dir: &std::path::Path,
    id: u64,
) -> usize {
    let queued = {
        let Ok(mut pending) = pending.lock() else {
            return 0;
        };
        if pending.is_empty() {
            return 0;
        }
        std::mem::take(&mut *pending)
    };
    let count = queued.len();
    let stamp = drain_stamp();
    for (key, bytes) in queued {
        let name = file_name(&key);
        // Unique per storage, per process and per drain: two runtimes or two
        // shells sharing a directory would otherwise write the same temp file,
        // and the loser's rename would publish a half-written one. The stamp
        // is thread-local, so it disambiguates only one storage's own drains —
        // the storage id does the rest.
        let temp = dir.join(format!(".{name}.{id}.{}.{}.tmp", std::process::id(), stamp));
        if std::fs::write(&temp, &bytes).is_err() {
            continue;
        }
        let deleted = {
            let Ok(mut removed) = removed.lock() else {
                continue;
            };
            // Under the lock: publish or drop, atomically against `remove`.
            if removed.contains(&key) {
                removed.remove(&key);
                true
            } else {
                std::fs::rename(&temp, dir.join(&name)).ok();
                false
            }
        };
        if deleted {
            std::fs::remove_file(&temp).ok();
        }
    }
    count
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

/// The runtime's storage for `scope`.
pub fn use_storage(scope: Scope) -> Rc<Storage> {
    let runtime = use_runtime();
    let map = Shared::with(&runtime, ScopeMap::default);
    if let Some(existing) = map.opened.borrow().get(&scope) {
        return Rc::clone(existing);
    }
    let dir = crate::scope::Paths::detect().dir(scope).to_path_buf();
    let opened = Rc::new(Storage::open(dir, scope));
    map.opened.borrow_mut().insert(scope, Rc::clone(&opened));
    opened
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_differ_never_share_a_file() {
        let keys = ["theme/accent", "theme accent", "theme?accent", "theme_accent"];
        let mut names: Vec<String> = keys.iter().map(|key| file_name(key)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), keys.len(), "distinct keys must not collide");
    }

    #[test]
    fn a_file_name_round_trips_to_its_key() {
        for key in ["theme", "mail.unread", "a/b", "café", "100%", "../up"] {
            let stem = encode(key);
            assert!(!stem.contains('/'), "{stem} must stay one path segment");
            assert_eq!(decode(&stem).as_deref(), Some(key));
        }
    }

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

    #[test]
    fn a_remove_wins_over_a_write_already_in_a_drain() {
        let dir = scratch_dir("remove-race");
        let storage = Storage::open(dir.clone(), Scope::Session);
        storage.write("gone", b"stale".to_vec());

        // The half of a concurrent drain that runs before `remove`: the take.
        let taken = {
            let mut pending = storage.pending.lock().expect("lock");
            Arc::new(Mutex::new(std::mem::take(&mut *pending)))
        };
        assert_eq!(taken.lock().expect("lock").len(), 1);

        storage.remove("gone");

        // The other half: the taken window publishes — but the key was
        // tombstoned in between, so it must stay deleted.
        drain(&taken, &storage.removed, &dir, storage.id);
        assert!(storage.read("gone").is_none());
        assert!(storage.keys().is_empty());

        // A write after the remove is a fresh value, not a resurrected one.
        storage.write("gone", b"fresh".to_vec());
        storage.flush();
        assert_eq!(storage.read("gone").as_deref(), Some(b"fresh".as_slice()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn two_storages_over_one_dir_get_distinct_temp_names() {
        let dir = scratch_dir("temp-names");
        let first = Storage::open(dir.clone(), Scope::Session);
        let second = Storage::open(dir, Scope::Session);
        assert_ne!(first.id, second.id, "temp files must not collide");
    }
}
