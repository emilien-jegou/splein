// Responsibility: One scope's write-behind queue — where a key waits, how it leaves, and what the
// drain that moved it reports.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;

use crate::lock::DirLock;
use crate::naming::file_name;

/// One key's state: bytes waiting for the disk, or a removal that a drain already
/// holding those bytes has to honour.
///
/// One enum rather than two collections, because the two facts were never
/// independent: the version this replaces kept pending bytes in one map and
/// tombstones in a set under a second lock, so a remove and a write could each
/// believe the other had happened.
enum KeyState {
    Pending(Vec<u8>),
    Removed,
}

/// What one drain did, as one value.
///
/// The counts are the point. `published + deleted + retained` is exactly what the
/// drain took, so a caller can tell "everything landed" from "some of it is still
/// waiting" without inspecting the queue — the version this replaces returned the
/// number of keys it *started* with, so a failed write counted as a success while
/// the value was already gone.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DrainReport {
    /// Keys whose bytes reached the disk.
    pub published: usize,
    /// Keys whose removal a drain in flight had to honour, instead of publishing
    /// bytes it was already holding.
    pub deleted: usize,
    /// Keys written back into the queue because the disk refused them — or because another process held
    /// the writer lock for the whole drain.
    pub retained: usize,
    /// Cache entries removed to stay inside the scope's byte budget.
    pub evicted: usize,
    /// Why each retained key came back, so a caller can say what went wrong.
    pub failures: Vec<(String, String)>,
}

impl DrainReport {
    /// Everything the drain took: `published + deleted + retained`.
    pub fn total(&self) -> usize {
        self.published + self.deleted + self.retained
    }
}

/// The queue a storage owns: every key that has not reached the disk yet.
pub(crate) struct Queue {
    entries: Mutex<HashMap<String, KeyState>>,
    /// Whether this is a cache scope, the only one a budget may empty.
    cache: bool,
    /// The scope's byte ceiling, or `0` for none.
    ///
    /// On the queue rather than on the storage because the *flusher thread* is the one that usually drains,
    /// and a ceiling the background writer cannot read is a ceiling that only applies when something else
    /// happens to flush.
    budget: std::sync::atomic::AtomicU64,
}

/// What became of one key's bytes.
///
/// `Retained` carries the value, so the failure path has the bytes it must put
/// back rather than having to remember to fetch them: a branch that handles the
/// error cannot lose the data by forgetting, which is the defect this replaces.
enum Outcome {
    Published,
    Deleted,
    Retained(Vec<u8>, String),
}

/// Where one drain's keys go.
///
/// `token` makes each temp file unique per storage, per process and per drain: two
/// runtimes or two shells sharing a directory would otherwise write the same temp
/// file, and the loser's rename would publish a half-written one.
#[derive(Clone, Copy)]
struct Sink<'a> {
    dir: &'a Path,
    token: u64,
}

/// Whether the lock-time half of a commit published the file.
enum Publish {
    Published,
    Deleted,
    Failed(String),
}

/// One number carrying both halves of a temp file's identity: the storage and the
/// drain. Interleaved rather than added, so two storages draining the same tick
/// cannot land on the same token.
fn combine(id: u64, stamp: u64) -> u64 {
    id.rotate_left(32) ^ stamp
}

/// A monotonic counter, so every drain in this process gets its own temp names.
fn stamp() -> u64 {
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

impl Queue {
    /// A queue for `cache` scopes (the only ones a budget may evict from).
    pub(crate) fn new(cache: bool) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            cache,
            budget: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Sets the scope's byte ceiling. `None` clears it.
    ///
    /// Silently ignored for a non-cache scope: a `Persistent` or `Session` value is the app's data, not a
    /// cache, and evicting one to make room would be deleting a setting.
    pub(crate) fn set_budget(&self, budget: Option<u64>) {
        if !self.cache {
            if budget.is_some() {
                tracing::warn!(
                    target: "riode::toolkit",
                    "store: a byte budget applies to the cache scope only; ignoring it here"
                );
            }
            return;
        }
        self.budget
            .store(budget.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    }

    /// Queues `bytes` for `key`, replacing anything already waiting.
    ///
    /// A write after a removal is a fresh value, which is why this overwrites the
    /// tombstone: the caller asked for the key to exist.
    pub(crate) fn enqueue(&self, key: &str, bytes: Vec<u8>) {
        self.entries
            .lock()
            .insert(key.to_string(), KeyState::Pending(bytes));
    }

    /// Records that `key` must not be published, even by a drain that already
    /// holds its bytes.
    pub(crate) fn removed(&self, key: &str) {
        self.entries
            .lock()
            .insert(key.to_string(), KeyState::Removed);
    }

    /// How many keys are waiting. Tests only: nothing in a shipped build needs to
    /// ask, and a public count would be a second answer to what `flush_report`
    /// already reports.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.lock().len()
    }

    /// Writes everything waiting into `dir`, atomically per key.
    ///
    /// One drain holds the directory's writer lock for all of its keys, not one per key: two shells sharing
    /// a scope would otherwise interleave their publishes, so a key written by both would take its final
    /// value from the interleaving rather than from either writer's order. A drain that cannot take the
    /// lock inside [`crate::lock::WAIT`] puts its keys back and says so — contention is a report, not an
    /// error the frame has to handle.
    pub(crate) fn drain(&self, dir: &Path, id: u64) -> DrainReport {
        let taken = self.take();
        let mut report = if taken.is_empty() {
            DrainReport::default()
        } else {
            match DirLock::take(dir) {
                Ok(guard) => {
                    let report = self.publish(taken, dir, id);
                    drop(guard);
                    report
                }
                Err(why) => return self.return_all(taken, why),
            }
        };
        // After the publish, not before: the keys this drain just wrote are the newest files in the
        // directory, so evicting first would make the drain's own keys candidates. Enforced even when the
        // drain had nothing to publish — a ceiling that only applies on a write is a ceiling an app sitting
        // still never reaches.
        let budget = self.budget.load(std::sync::atomic::Ordering::Relaxed);
        if budget > 0 {
            report.evicted = crate::entries::evict_to_budget(dir, budget);
        }
        report
    }

    /// Puts a whole drain's keys back, because it never got to run.
    fn return_all(&self, taken: Vec<(String, KeyState)>, why: String) -> DrainReport {
        let mut report = DrainReport::default();
        let mut entries = self.entries.lock();
        for (key, state) in taken {
            if matches!(state, KeyState::Pending(_)) {
                report.retained += 1;
                report.failures.push((key.clone(), why.clone()));
            }
            // `or_insert`, never `insert`: a write that landed while this drain was waiting is newer than
            // the bytes coming back, so it wins.
            entries.entry(key).or_insert(state);
        }
        report
    }

    /// The first half of a drain: everything waiting, so the disk work can happen
    /// outside the lock.
    fn take(&self) -> Vec<(String, KeyState)> {
        self.entries.lock().drain().collect()
    }

    /// The second half: what [`Queue::take`] removed, moved to the disk.
    ///
    /// Split from the take so a test can stand in the window between them — that
    /// window is where a concurrent removal has to win, and it is the only reason
    /// the take and the publish are two steps at all.
    fn publish(&self, taken: Vec<(String, KeyState)>, dir: &Path, id: u64) -> DrainReport {
        let mut report = DrainReport::default();
        let sink = Sink {
            dir,
            token: combine(id, stamp()),
        };
        for (key, state) in taken {
            let bytes = match state {
                // A tombstone with no bytes: the unlink already happened, and the
                // entry existed only so a drain in flight could see it.
                KeyState::Removed => continue,
                KeyState::Pending(bytes) => bytes,
            };
            match self.commit(sink, &key, bytes) {
                Outcome::Published => report.published += 1,
                Outcome::Deleted => report.deleted += 1,
                Outcome::Retained(bytes, why) => {
                    report.retained += 1;
                    report.failures.push((key.clone(), why));
                    // `or_insert`, never `insert`: a write that raced this drain
                    // is newer than the bytes coming back, so it wins.
                    self.entries
                        .lock()
                        .entry(key)
                        .or_insert(KeyState::Pending(bytes));
                }
            }
        }
        report
    }

    /// Publishes one key: temp file outside the lock, rename under it.
    ///
    /// The temp file is written first (the slow part) and the rename happens under
    /// the queue lock, so a concurrent [`Queue::removed`] cannot be reordered
    /// around it: either the tombstone lands first and the drain drops its copy, or
    /// the rename lands first and the removal's unlink deletes the file.
    fn commit(&self, sink: Sink<'_>, key: &str, bytes: Vec<u8>) -> Outcome {
        let name = file_name(key);
        let temp = sink.dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), sink.token));
        if let Err(error) = std::fs::write(&temp, &bytes) {
            return Outcome::Retained(
                bytes,
                format!("store: could not write {}: {error}", temp.display()),
            );
        }
        let publish = {
            let mut entries = self.entries.lock();
            if matches!(entries.get(key), Some(KeyState::Removed)) {
                entries.remove(key);
                Publish::Deleted
            } else {
                match std::fs::rename(&temp, sink.dir.join(&name)) {
                    Ok(()) => Publish::Published,
                    Err(error) => Publish::Failed(format!("store: could not publish {name}: {error}")),
                }
            }
        };
        match publish {
            Publish::Published => Outcome::Published,
            Publish::Deleted => {
                // The removal already unlinked the file; the temp is ours to drop.
                std::fs::remove_file(&temp).ok();
                Outcome::Deleted
            }
            Publish::Failed(why) => {
                std::fs::remove_file(&temp).ok();
                Outcome::Retained(bytes, why)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "riode-store-queue-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn a_drain_reports_only_what_landed() {
        let dir = scratch_dir("report");
        let queue = Queue::new(false);
        queue.enqueue("one", b"1".to_vec());
        queue.enqueue("two", b"2".to_vec());
        queue.removed("three");

        let report = queue.drain(&dir, 1);

        assert_eq!(report.published, 2);
        assert_eq!(report.retained, 0);
        // A tombstone with no bytes behind it is not a deletion the drain did:
        // `remove` already unlinked the file, so the entry is only dropped.
        assert_eq!(report.deleted, 0);
        assert_eq!(report.total(), 2);
        assert_eq!(std::fs::read(dir.join(file_name("one"))).unwrap(), b"1");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Regression: a failed write used to count as published while the value was
    /// already out of the queue, so `flush()` claimed a key that no reader could
    /// ever get back.
    #[test]
    fn a_failed_write_is_retained_and_reported() {
        let dir = scratch_dir("failed-write");
        let queue = Queue::new(false);
        queue.enqueue("setting", b"value".to_vec());
        std::fs::remove_dir_all(&dir).expect("the directory must be gone for this test");

        let report = queue.drain(&dir, 1);

        assert_eq!(report.published, 0);
        assert_eq!(report.retained, 1);
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].0, "setting");
        assert_eq!(queue.len(), 1, "the key must still be waiting");

        // The disk comes back: the same bytes land, unchanged.
        std::fs::create_dir_all(&dir).expect("mkdir");
        assert_eq!(queue.drain(&dir, 1).published, 1);
        assert_eq!(std::fs::read(dir.join(file_name("setting"))).unwrap(), b"value");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The rename is the other way a publish can fail, and it used to be discarded
    /// with `.ok()`: counted, not restored, and gone.
    #[test]
    fn a_failed_rename_is_retained_and_reported() {
        let dir = scratch_dir("failed-rename");
        let queue = Queue::new(false);
        queue.enqueue("setting", b"value".to_vec());
        // A directory where the file has to go: the rename cannot succeed, while
        // the temp write it precedes does.
        std::fs::create_dir_all(dir.join(file_name("setting"))).expect("blocking dir");

        let report = queue.drain(&dir, 1);

        assert_eq!(report.published, 0);
        assert_eq!(report.retained, 1);
        assert_eq!(queue.len(), 1);

        std::fs::remove_dir_all(dir.join(file_name("setting"))).expect("unblock");
        assert_eq!(queue.drain(&dir, 1).published, 1);
        assert_eq!(std::fs::read(dir.join(file_name("setting"))).unwrap(), b"value");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A removal that lands between the take and the publish wins, which is the
    /// only reason the drain has two halves.
    #[test]
    fn a_removal_in_the_window_beats_the_publish() {
        let dir = scratch_dir("remove-race");
        let queue = Queue::new(false);
        queue.enqueue("gone", b"stale".to_vec());
        let taken = queue.take();
        assert_eq!(taken.len(), 1);

        queue.removed("gone");
        let report = queue.publish(taken, &dir, 1);

        assert_eq!(report.deleted, 1);
        assert_eq!(report.published, 0);
        assert!(std::fs::read(dir.join(file_name("gone"))).is_err());

        // A write after the removal is a fresh value, not a resurrected one.
        queue.enqueue("gone", b"fresh".to_vec());
        assert_eq!(queue.drain(&dir, 1).published, 1);
        assert_eq!(std::fs::read(dir.join(file_name("gone"))).unwrap(), b"fresh");
        std::fs::remove_dir_all(&dir).ok();
    }
}
