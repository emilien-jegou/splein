// Responsibility: Change detection for a file a scope owns, by modification time.

// Lifted from `riode-toolkit-io`'s config watcher so a store scope and a config
// file cannot disagree about "did this change". The baseline is captured
// synchronously, on the reactive thread, before any watching thread starts: a
// write that lands before the thread's first tick must still read as a change,
// and a baseline taken inside the thread races the very edit it exists to catch.

use std::path::Path;
use std::time::SystemTime;

/// The modification-time state of one watched file.
#[derive(Clone, Debug, Default)]
pub struct MtimeWatch {
    last_modified: Option<SystemTime>,
    seen: bool,
}

impl MtimeWatch {
    /// Captures the current baseline for `path` (absent file = no baseline).
    pub fn initial(path: impl AsRef<Path>) -> Self {
        let last_modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        Self {
            last_modified,
            seen: last_modified.is_some(),
        }
    }

    /// The current baseline.
    pub fn last_modified(&self) -> Option<SystemTime> {
        self.last_modified
    }

    /// Whether a file has ever been observed at this path.
    pub fn existed(&self) -> bool {
        self.seen
    }

    /// Reads `path` when its modification time moved, and rebases.
    ///
    /// Returns `None` when nothing changed. An unreadable or deleted file is
    /// reported as `None` and rebased, so a deletion does not spin.
    pub fn reload_if_changed(&mut self, path: impl AsRef<Path>) -> Option<String> {
        let path = path.as_ref();
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if modified.is_none() {
            self.last_modified = None;
            self.seen = false;
            return None;
        }
        if modified == self.last_modified {
            return None;
        }
        self.last_modified = modified;
        self.seen = true;
        std::fs::read_to_string(path).ok()
    }

    /// Forgets the baseline, so the next `reload_if_changed` reads the file.
    ///
    /// The write-behind path uses this after its own write: a flush must not
    /// look like an external edit.
    pub fn rebase(&mut self, path: impl AsRef<Path>) {
        self.last_modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        self.seen = self.last_modified.is_some();
    }
}
