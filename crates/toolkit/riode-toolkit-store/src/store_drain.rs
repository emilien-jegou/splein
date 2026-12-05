// Responsibility: The write-behind drain — one atomic publish per key.

use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::storage::{drain_stamp, file_name};

/// Writes everything queued into `dir`, atomically per key.
///
/// The temp file is written outside the locks (the slow part); the publish —
/// or the drop, when the key was removed in the meantime — happens under the
/// removal mutex, so a concurrent [`Storage::remove`] cannot be reordered
/// around a rename: either the tombstone lands first and the drain skips, or
/// the rename lands first and the remove's unlink deletes the file.
pub(super) fn drain(
    pending: &Arc<Mutex<HashMap<String, Vec<u8>>>>,
    removed: &Arc<Mutex<HashSet<String>>>,
    dir: &Path,
    id: u64,
) -> usize {
    let queued = {
        let mut pending = pending.lock();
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
            let mut removed = removed.lock();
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