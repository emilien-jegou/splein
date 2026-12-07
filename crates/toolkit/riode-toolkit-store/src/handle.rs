// Responsibility: The key space a write lands in — the root, or a namespace's.

use std::rc::Rc;

use crate::scope::Scope;
use crate::storage::Storage;

/// Where a key is written: one scope's storage, plus the prefix that separates
/// one crate's keys from another's.
///
/// Every typed layer (`use_stored`, `use_persist`, `use_record`, `use_cached`)
/// reads and writes through this, so "which file does this key become" has one
/// answer in the crate instead of one per hook — and a namespace is a prefix,
/// not a second storage, so a namespace costs no flusher thread and shares the
/// scope's coalescing queue.
#[derive(Clone)]
pub(crate) struct Handle {
    storage: Rc<Storage>,
    /// Empty for the app's own space, `name/` inside a namespace.
    ///
    /// The trailing slash is what keeps the boundary real: without it a
    /// namespace `theme` would own the key `accent` and `accent-ish` alike, and
    /// a key chosen to read like a prefix — `theme/accent` in the root space —
    /// would collide with another crate's `accent`.
    prefix: String,
}

impl Handle {
    /// The app's own key space.
    pub(crate) fn root(storage: Rc<Storage>) -> Self {
        Self {
            storage,
            prefix: String::new(),
        }
    }

    /// A named key space — see [`crate::Namespace`].
    pub(crate) fn prefixed(storage: Rc<Storage>, name: &str) -> Self {
        Self {
            storage,
            prefix: format!("{name}/"),
        }
    }

    /// The key as it lands on disk.
    pub(crate) fn full(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    /// This handle's own keys, prefix stripped.
    pub(crate) fn keys(&self) -> std::io::Result<Vec<String>> {
        Ok(self
            .storage
            .keys()?
            .into_iter()
            .filter_map(|key| key.strip_prefix(&self.prefix).map(str::to_string))
            .collect())
    }

    pub(crate) fn read(&self, key: &str) -> std::io::Result<Option<Vec<u8>>> {
        self.storage.read(&self.full(key))
    }

    pub(crate) fn write(&self, key: &str, bytes: Vec<u8>) {
        self.storage.write(&self.full(key), bytes);
    }

    pub(crate) fn remove(&self, key: &str) -> bool {
        self.storage.remove(&self.full(key))
    }

    pub(crate) fn flush(&self) -> usize {
        self.storage.flush()
    }

    pub(crate) fn scope(&self) -> Scope {
        self.storage.scope()
    }
}
