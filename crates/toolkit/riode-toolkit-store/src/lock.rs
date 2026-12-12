// Responsibility: The writer lock one scope's drain holds, so two processes do not interleave their
// publishes into one directory.

// `flock` would be one call, and `fs4` is not a dependency this crate takes for it: an advisory lock on a
// *file a process may be killed while holding* needs the staleness answer anyway, and `O_EXCL` gives it.
// The lock is the file's existence, the mtime is its age, and a lock older than `STALE` is a process that
// will not come back.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long a drain waits for another process's lock before it reports contention.
pub(crate) const WAIT: Duration = Duration::from_millis(250);

/// How long a lock file may exist before it is presumed abandoned.
///
/// Above the wait, so a live writer is never broken; well under a human's patience, so a crashed shell
/// does not wedge the store for the rest of the session.
const STALE: Duration = Duration::from_secs(5);

/// The lock file's name inside a scope directory.
const NAME: &str = ".writer.lock";

/// A held writer lock. Dropping it releases it.
#[derive(Debug)]
pub(crate) struct DirLock {
    path: PathBuf,
}

impl DirLock {
    /// Takes `dir`'s writer lock, waiting up to `WAIT` and breaking a lock older than [`STALE`].
    ///
    /// `Err` carries the sentence a drain reports: this is contention, not a failure, so it belongs in
    /// `DrainReport::failures` beside the disk errors rather than panicking a frame.
    pub(crate) fn take(dir: &Path) -> Result<Self, String> {
        // No `create_dir_all`: a store whose directory vanished is not a store this drain may resurrect.
        // The directory is `Storage::open`'s to create, and a drain that made it would turn "the disk went
        // away" into a silent success — which is the exact failure `DrainReport::retained` exists for.
        let path = dir.join(NAME);
        let deadline = std::time::Instant::now() + WAIT;
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if break_stale(&path) {
                        continue;
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err(format!(
                            "store: {} is held by another writer; these keys stay queued",
                            path.display()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => {
                    return Err(format!(
                        "store: could not take the writer lock {}: {error}",
                        path.display()
                    ))
                }
            }
        }
    }

    /// The lock file, for a test that wants to look at it.
    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for DirLock {
    fn drop(&mut self) {
        std::fs::remove_file(&self.path).ok();
    }
}

/// Removes a lock file nobody could still be holding. Reports whether it did.
fn break_stale(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        // It vanished between the failed create and this stat: the writer is gone and the next attempt
        // will win. Reporting `true` means "try again now".
        return true;
    };
    let age = metadata
        .modified()
        .ok()
        .and_then(|written| SystemTime::now().duration_since(written).ok())
        .unwrap_or_default();
    if age <= STALE {
        return false;
    }
    tracing::warn!(
        target: "riode::toolkit",
        lock = %path.display(),
        ?age,
        "store: breaking a writer lock left by a process that will not come back"
    );
    std::fs::remove_file(path).is_ok()
}

#[cfg(test)]
#[path = "lock_tests.rs"]
mod tests;
