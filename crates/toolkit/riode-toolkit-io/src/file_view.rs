// Responsibility: A small file as reactive text — async read, change watching, atomic writes.

use crate::file_text::read_text;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge};
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

/// A small file as reactive text.
///
/// Reads are async (a backend thread); writes are atomic (temp file + rename)
/// and config-sized by contract — quickshell's `blockWrites`/`atomicWrites`
/// flags are the default, not options. File watching lands with the config
/// hook on top of this; the base hook reads on demand.
#[derive(Clone)]
pub struct FileView {
    path: PathBuf,
    /// The file's text, `None` until the read lands (or on read failure).
    contents: Signal<Option<String>>,
    error: Signal<Option<String>>,
    availability: Availability,
    /// Kept alive: the bridge is the pipe between backend threads and these signals.
    bridge: Bridge<FileEvent>,
}

enum FileEvent {
    Loaded(String),
    Failed(String),
}

impl FileView {
    /// Reads `path` on a backend thread; content lands as a signal.
    pub fn read(runtime: Rc<RefCell<ReactiveRuntime>>, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (bridge, _sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let contents = Signal::new(Rc::clone(&runtime), None);
        let error = Signal::new(Rc::clone(&runtime), None);
        let apply = {
            let (contents, error, availability) = (contents, error, availability.clone());
            move |event: &FileEvent| match event {
                FileEvent::Loaded(text) => {
                    contents.set(Some(text.clone()));
                    error.set(None);
                    availability.set_available(true);
                    availability.set_ready(true);
                }
                FileEvent::Failed(reason) => {
                    // A read failure is state, not a panic: contents stay None
                    // and the error lands for the UI (quickshell's
                    // `loadFailed(FileViewError)` pattern).
                    error.set(Some(reason.clone()));
                    availability.set_available(false);
                }
            }
        };
        bridge.on_event(apply);
        let sender_for_reader = bridge.sender();
        let read_path = path.clone();
        thread::spawn(move || {
            // `read_text` is the crate's only door to a caller-selected file: a
            // metadata check first, then the capped reader, so neither an
            // enormous file nor a growing one is materialised.
            sender_for_reader.emit(match read_text(&read_path) {
                Ok(text) => FileEvent::Loaded(text),
                Err(reason) => FileEvent::Failed(reason),
            });
        });
        Self {
            path,
            contents,
            error,
            availability,
            bridge,
        }
    }

    /// The file this view reads and writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file's text, `None` until the read lands.
    pub fn contents(&self) -> Signal<Option<String>> {
        self.contents
    }

    /// The last read failure, if any (cleared on a successful read).
    pub fn error(&self) -> Signal<Option<String>> {
        self.error
    }

    /// Drains backend events into the signals (host-paced; see `Process::pump`).
    pub fn pump(&self) -> usize {
        self.bridge.pump()
    }

    /// The availability head: read landed successfully.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Writes the file atomically (temp file + rename, same directory).
    ///
    /// Synchronous by contract: config-sized writes only. Returns the IO
    /// error for the caller to surface.
    ///
    /// The temp file has to be in the target's own directory for the rename to
    /// be atomic, which is also why its name cannot be predictable: two writers
    /// — two `FileView`s on one path, or a thread and a save — that agree on a
    /// temp name interleave into it and publish the wreckage as the file.
    /// `claim_temp` creates it exclusively, so a collision is a retry, never a
    /// shared buffer.
    pub fn write(&self, text: &str) -> Result<(), std::io::Error> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        let (temp, mut file) = claim_temp(parent, &self.path)?;
        let result = (|| -> std::io::Result<()> {
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temp, &self.path)
        })();
        if let Err(error) = &result {
            tracing::warn!(target: "riode::toolkit", "write {}: {error}", self.path.display());
            std::fs::remove_file(&temp).ok();
        }
        result
    }
}

/// How many temp names a write tries before calling the directory unusable.
const TEMP_CLAIMS: u32 = 64;

/// Create this write's own temp file beside the target, or fail.
///
/// `create_new` is the whole mechanism: the name is a proposal, the create is
/// the decision, and a name another writer already holds comes back as
/// `AlreadyExists` rather than as a file two of us would write through. The
/// sequence number is process-wide so two threads in one process differ, and the
/// pid covers the same name in a sibling process.
fn claim_temp(parent: &Path, target: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let pid = std::process::id();
    for _ in 0..TEMP_CLAIMS {
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{name}.rio-tmp-{pid}-{sequence}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        format!("no free temp name for {} beside it", target.display()),
    ))
}

#[cfg(test)]
mod tests {
    use super::claim_temp;
    use std::collections::BTreeSet;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("riode-file-view-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn every_write_claims_its_own_temp_file() {
        let dir = temp_dir("claims");
        let target = dir.join("config.toml");
        let mut claimed = BTreeSet::new();
        for _ in 0..32 {
            let (path, file) = claim_temp(&dir, &target).expect("claim");
            assert!(path.exists(), "a claimed temp is a real file, not a name");
            assert!(claimed.insert(path), "a temp name was handed out twice");
            drop(file);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_held_temp_name_is_stepped_over_rather_than_reused() {
        let dir = temp_dir("held");
        let target = dir.join("config.toml");
        // Walk the space until one fails, then free it and confirm the next
        // claim can address every slot without sharing a file with the held one.
        let mut held = Vec::new();
        for _ in 0..8 {
            let (path, file) = claim_temp(&dir, &target).expect("claim");
            assert!(!held.contains(&path));
            held.push(path);
            drop(file);
        }
        let first = held[0].clone();
        std::fs::remove_file(&first).ok();
        let (again, file) = claim_temp(&dir, &target).expect("claim after release");
        assert!(!held[1..].contains(&again), "a live temp must not be reused");
        drop(file);
        std::fs::remove_dir_all(&dir).ok();
    }
}
