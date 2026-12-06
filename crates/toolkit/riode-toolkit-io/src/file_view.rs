// Responsibility: A small file as reactive text — async read, change watching, atomic writes.

use crate::file_text::read_text;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge};
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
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
    pub fn write(&self, text: &str) -> Result<(), std::io::Error> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        let temp = parent.join(format!(
            ".{}.rio-tmp-{}",
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file"),
            std::process::id()
        ));
        let result = (|| -> std::io::Result<()> {
            let mut file = std::fs::File::create(&temp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temp, &self.path)
        })();
        if let Err(error) = &result {
            tracing::warn!(target: "riode::toolkit", "write {}: {error}", self.path.display());
            std::fs::remove_file(&temp).ok();
        }
        result
    }
}
