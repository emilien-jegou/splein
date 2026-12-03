// Responsibility: The files backend — one JSON file per key, atomic per write.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::Backend;

/// The process-wide source of temp-file uniqueness: pid plus a monotonically
/// increasing counter, so two threads (the flusher and a reactive writer) or
/// two storages over one directory can never share a temp path — a shared one
/// lets the loser's rename publish a half-written file.
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// The next unique temp path for `name` in `dir`.
///
/// A hook, so tests can assert distinctness under concurrency without spying
/// on the filesystem.
pub fn temp_path(dir: &Path, name: &str) -> PathBuf {
    let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), serial))
}

/// A directory of per-key JSON files.
pub struct FilesBackend {
    dir: PathBuf,
}

impl FilesBackend {
    /// A backend over `dir`, which must already exist (see
    /// [`crate::paths::ensure_dir`]).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// A key's file name: percent-escaped, then suffixed `.json`.
    fn file_name(&self, key: &str) -> String {
        format!("{}.json", encode(key))
    }
}

/// Escapes every byte outside `[A-Za-z0-9._-]` as `%XX` (two uppercase hex
/// digits). The escape is injective and reversible — folding punctuation to
/// `_` instead would map `theme/accent`, `theme accent` and `theme?accent`
/// onto one file — and `%XX` contains no path separator, so a key is always
/// one path segment.
fn encode(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for byte in key.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The inverse of [`encode`]; `None` for a file this store did not write.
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

impl Backend for FilesBackend {
    #[tracing::instrument(skip_all, fields(key, bytes = bytes.len()))]
    fn put(&mut self, key: &str, bytes: &[u8]) -> io::Result<()> {
        let name = self.file_name(key);
        // Unique per write (pid + counter): concurrent puts from the flusher
        // and a reactive writer must not race onto one temp path.
        let temp = temp_path(&self.dir, &name);
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, self.dir.join(name))
    }

    #[tracing::instrument(skip_all, fields(key))]
    fn get(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.dir.join(self.file_name(key))) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn remove(&mut self, key: &str) -> bool {
        std::fs::remove_file(self.dir.join(self.file_name(key))).is_ok()
    }

    fn keys(&self) -> Vec<String> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "riode-store-files-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn a_file_name_round_trips_and_never_collides() {
        for key in ["theme", "a/b", "café", "100%", "../up"] {
            let stem = encode(key);
            assert!(!stem.contains('/'), "{stem} must stay one path segment");
            assert_eq!(decode(&stem).as_deref(), Some(key));
        }
        let mut names: Vec<String> = ["theme/accent", "theme accent", "theme?accent"]
            .iter()
            .map(|key| encode(key))
            .collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 3, "distinct keys must not share a file");
    }

    #[test]
    fn concurrent_puts_get_distinct_temp_paths() {
        let dir = Arc::new(scratch("temp-unique"));
        let seen: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        let mut handles = Vec::new();
        for _ in 0..2 {
            let dir = Arc::clone(&dir);
            let seen = Arc::clone(&seen);
            handles.push(std::thread::spawn(move || {
                for _ in 0..2 {
                    let temp = temp_path(&dir, "k.json");
                    seen.lock().expect("lock").insert(temp);
                }
            }));
        }
        for handle in handles {
            handle.join().expect("join");
        }
        assert_eq!(
            seen.lock().expect("lock").len(),
            4,
            "every write must own its temp path"
        );
        std::fs::remove_dir_all(&*dir).ok();
    }

    #[test]
    fn a_put_lands_under_its_escaped_name() {
        let dir = scratch("put");
        let mut backend = FilesBackend::new(dir.clone());
        Backend::put(&mut backend, "a/b", b"1").expect("put");
        assert_eq!(
            Backend::get(&backend, "a/b").expect("get"),
            Some(b"1".to_vec())
        );
        assert_eq!(backend.keys(), vec!["a/b".to_string()]);
        assert!(Backend::remove(&mut backend, "a/b"));
        assert_eq!(Backend::get(&backend, "a/b").expect("get"), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
