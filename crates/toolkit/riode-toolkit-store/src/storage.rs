// Responsibility: One scope's files — atomic reads, coalesced writes, and a flush.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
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
                thread::sleep(Duration::from_millis(40));
                drain(&flushing, &thread_dir);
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
                let stem = name.strip_suffix(".json")?;
                decode(stem)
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
    let stamp = drain_stamp();
    for (key, bytes) in queued {
        let name = file_name(&key);
        let path = dir.join(&name);
        // Unique per writer *and* per drain: two runtimes or two shells sharing a
        // directory would otherwise write the same temp file, and the loser's
        // rename would publish a half-written one.
        let temp = dir.join(format!(".{name}.{}.{stamp}.tmp", std::process::id()));
        if std::fs::write(&temp, &bytes).is_ok() {
            std::fs::rename(&temp, &path).ok();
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
}
