// Responsibility: One scope's files — atomic reads, coalesced writes, and a flush.

use std::collections::HashMap;
use std::path::PathBuf;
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
}

impl Storage {
    /// Opens (and creates) a scope's directory, starting its flusher.
    #[tracing::instrument(skip_all, fields(scope = ?scope, dir = %dir.display()))]
    pub fn open(dir: PathBuf, scope: Scope) -> Self {
        std::fs::create_dir_all(&dir).ok();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let flushing = Arc::clone(&pending);
        let thread_dir = dir.clone();
        thread::Builder::new()
            .name(format!("riode-store-{scope:?}"))
            .spawn(move || loop {
                // Exit when the store is gone: nothing holds the queue but us.
                if Arc::strong_count(&flushing) == 1 {
                    return;
                }
                thread::sleep(Duration::from_millis(40));
                drain(&flushing, &thread_dir);
            })
            .ok();
        Self {
            dir,
            scope,
            pending,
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
    pub fn write(&self, key: &str, bytes: Vec<u8>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(key.to_string(), bytes);
        }
    }

    /// Writes everything queued, now. Returns how many keys landed.
    pub fn flush(&self) -> usize {
        drain(&self.pending, &self.dir)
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
                name.strip_suffix(".json").map(|stem| stem.to_string())
            })
            .collect()
    }

    /// Deletes a key, from disk and from the queue.
    pub fn remove(&self, key: &str) -> bool {
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(key);
        }
        std::fs::remove_file(self.path_for(key)).is_ok()
    }

    fn path_for(&self, key: &str) -> PathBuf {
        // A key is a path segment, so it must not be able to contain one.
        let safe: String = key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
            .collect();
        self.dir.join(format!("{safe}.json"))
    }
}

/// Writes everything queued into `dir`, atomically per key.
fn drain(pending: &Arc<Mutex<HashMap<String, Vec<u8>>>>, dir: &std::path::Path) -> usize {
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
    for (key, bytes) in queued {
        let safe = key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
            .collect::<String>();
        let path = dir.join(format!("{safe}.json"));
        let temp = dir.join(format!(".{safe}.tmp"));
        if std::fs::write(&temp, &bytes).is_ok() {
            std::fs::rename(&temp, &path).ok();
        }
    }
    count
}

/// The runtime's storage for `scope`.
pub fn use_storage(scope: Scope) -> Shared<Storage> {
    let runtime = use_runtime();
    let paths = crate::scope::Paths::detect();
    let dir = paths.dir(scope).to_path_buf();
    Shared::with(&runtime, move || Storage::open(dir, scope))
}
