// Responsibility: That the writer lock keeps two drains apart, and that a lock left by a dead process does
// not wedge the store.

use std::time::Duration;

use super::*;

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "riode-store-lock-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn a_held_lock_is_contention_and_it_is_released_by_dropping() {
    let dir = scratch("held");

    let held = DirLock::take(&dir).expect("the first taker wins");
    // A second taker waits its `WAIT` and then says so, rather than publishing underneath the first one.
    let started = std::time::Instant::now();
    let error = DirLock::take(&dir).expect_err("the lock is held");
    assert!(error.contains("another writer"), "{error}");
    assert!(
        started.elapsed() >= WAIT,
        "it waits the stated window before reporting contention"
    );

    // Dropping is all a release is.
    drop(held);
    assert!(!held_path(&dir).exists(), "the lock file is gone");
    DirLock::take(&dir).expect("and the next drain may go");
}

#[test]
fn a_lock_left_by_a_dead_process_is_broken_once_it_is_old_enough() {
    let dir = scratch("stale");
    let path = held_path(&dir);
    std::fs::write(&path, b"").expect("a lock nobody holds");

    // Fresh: the taker still waits and reports, because a live writer looks exactly like this.
    let error = DirLock::take(&dir).expect_err("a fresh lock is somebody's");
    assert!(error.contains("another writer"), "{error}");

    // Old: presumed abandoned. The test ages the file rather than sleeping past `STALE`.
    age(&path, STALE + Duration::from_secs(1));
    DirLock::take(&dir).expect("an abandoned lock is broken");
}

fn held_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join(NAME)
}

/// Backdates a file so `STALE` can be tested without waiting five seconds for it.
///
/// `File::set_modified` is the whole mechanism: the lock's age *is* its mtime, which is what makes a
/// crashed process distinguishable from a live one without a lock protocol of our own.
fn age(path: &std::path::Path, by: Duration) {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("the lock file");
    let when = std::time::SystemTime::now() - by;
    file.set_modified(when).expect("backdate the lock");
}
