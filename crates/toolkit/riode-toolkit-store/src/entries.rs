// Responsibility: One key's bytes on the disk — read and listing, with "absent" and "unreadable" kept apart.

use std::path::Path;

use crate::naming::decode;

/// Reads one key's bytes, keeping "absent" and "unreadable" apart.
///
/// `.ok()` answered `None` for every failure — a permission error, a device
/// error, a directory where a file was expected — which is the same answer a
/// missing key gives. A caller cannot then tell "no stored value, use the
/// default" from "there is a value and this process may not read it", and the
/// first arms a default over the second. `NotFound` is the only absence.
pub(crate) fn read_key(path: &Path, key: &str) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => {
            tracing::warn!(
                target: "riode::toolkit",
                key,
                %error,
                "store: a key exists but could not be read"
            );
            Err(error)
        }
    }
}

/// Every key present in `dir`.
///
/// `NotFound` is an empty store; anything else is an unreadable one, and the
/// difference matters to a caller about to treat "nothing here" as a reason to
/// write.
pub(crate) fn keys_in(dir: &Path) -> std::io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".json")?;
            decode(stem)
        })
        .collect())
}

/// One key file: its path, its size, and when it was last written.
struct Present {
    path: std::path::PathBuf,
    key: String,
    bytes: u64,
    written: std::time::SystemTime,
}

/// Removes the least-recently-written entries until `dir` fits in `budget`. Returns how many went.
///
/// **Written**, not read: the filesystem's mtime is the only ordering available without a second index to
/// keep in step with the files, and this store has twice refused a second source of truth. So the rule is
/// "the value nobody has rewritten for longest" — a cold search, a feed from last week — which is the right
/// answer for a cache of remote reads and an honest one everywhere else.
///
/// A directory that cannot be read evicts nothing: a budget is a safety valve, and a valve that empties the
/// cache because a disk hiccuped on `read_dir` is worse than the overflow.
pub(crate) fn evict_to_budget(dir: &Path, budget: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut present: Vec<Present> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".json")?;
            let key = decode(stem)?;
            let metadata = entry.metadata().ok()?;
            Some(Present {
                bytes: metadata.len(),
                written: metadata.modified().ok()?,
                path: entry.path(),
                key,
            })
        })
        .collect();
    let mut total: u64 = present.iter().map(|entry| entry.bytes).sum();
    if total <= budget {
        return 0;
    }
    present.sort_by_key(|entry| entry.written);
    let mut evicted = 0;
    for entry in present {
        if total <= budget {
            break;
        }
        match std::fs::remove_file(&entry.path) {
            Ok(()) => {
                total = total.saturating_sub(entry.bytes);
                evicted += 1;
                tracing::debug!(
                    target: "riode::toolkit",
                    key = entry.key.as_str(),
                    bytes = entry.bytes,
                    "store: evicted a cache entry to stay inside its byte budget"
                );
            }
            Err(error) => tracing::warn!(
                target: "riode::toolkit",
                key = entry.key.as_str(),
                %error,
                "store: could not evict a cache entry"
            ),
        }
    }
    evicted
}

#[cfg(test)]
mod tests {
    use super::{keys_in, read_key};

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("riode-store-entries-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    /// A key this process may not read is not a missing key. The difference is
    /// the whole point: absence tells a caller to use its default, and a default
    /// written over a file that merely could not be read is the data loss.
    #[test]
    fn an_unreadable_key_is_an_error_not_an_absence() {
        use std::os::unix::fs::PermissionsExt;

        let dir = scratch("unreadable");
        let path = dir.join("secret.json");
        std::fs::write(&path, b"value").expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("chmod");

        let unreadable = std::fs::read(&path).is_err();
        let read = read_key(&path, "secret");
        // Restore before asserting, so a failed assertion cannot leave a 0o000
        // file behind for the next run.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();

        if unreadable {
            match read {
                Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied),
                other => panic!("a permission failure must not read as absence: {other:?}"),
            }
        }
        assert!(
            read_key(&dir.join("never-written.json"), "never-written")
                .expect("read")
                .is_none(),
            "a key that is not there is the absence, and only that"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_directory_is_an_empty_store_not_a_failure() {
        let dir = scratch("empty");
        let missing = dir.join("gone");
        assert!(keys_in(&missing).expect("keys").is_empty());
        assert!(keys_in(&dir).expect("keys").is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
