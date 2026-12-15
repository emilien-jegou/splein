// Responsibility: The desktop entries head — XDG data dirs, scanned live.

use crate::entry::{parse, AppEntry};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Head events, applied on the reactive thread.
#[derive(Clone, Debug)]
pub enum DesktopEvent {
    /// A full rescan finished; the list is replaced.
    Synced(Vec<AppEntry>),
}

/// The desktop entries head: every launchable application in the XDG data
/// dirs, rescanned on poll. Derived state (`by_id`, filtering) reads `all`.
#[derive(Clone)]
pub struct DesktopEntries {
    all: Signal<Vec<AppEntry>>,
    availability: Availability,
    /// The poller's lease: the thread exits when only its own clone remains.
    pub(crate) live: Arc<()>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl DesktopEntries {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: no entries. Tests feed [`DesktopEvent`]s through
    /// [`DesktopEntries::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            all: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(runtime),
            live: Arc::new(()),
        }
    }

    /// Every launchable application, sorted by display name. The source of
    /// truth; derived views read this.
    pub fn all(&self) -> Signal<Vec<AppEntry>> {
        self.all
    }

    /// Whether the backing source is alive and current.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// One entry by id (`firefox`), if launchable.
    pub fn by_id(&self, id: &str) -> Option<AppEntry> {
        self.all
            .get()
            .into_iter()
            .find(|entry| entry.id == id && entry.is_launchable())
    }

    /// Applies one head event. Runs on the reactive thread.
    pub fn handle(&self, event: &DesktopEvent) {
        match event {
            DesktopEvent::Synced(entries) => {
                self.all.set(entries.clone());
                self.availability.set_available(true);
                self.availability.set_ready(true);
            }
        }
    }
}

/// Scans `dirs` (in priority order; first entry id wins) for launchable
/// applications. `locale` selects localized names.
pub fn scan(dirs: &[PathBuf], locale: &str) -> Vec<AppEntry> {
    let mut entries: Vec<AppEntry> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let applications = dir.join("applications");
        let mut files: Vec<(PathBuf, String)> = Vec::new();
        collect_desktop_files(&applications, "", &mut files);
        files.sort();
        for (path, id) in files {
            if !seen.insert(id.clone()) {
                continue; // earlier data dir wins, per the spec
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                let entry = parse()
                    .id(&id)
                    .path(&path)
                    .text(&text)
                    .locale(locale)
                    .call();
                if entry.is_launchable() {
                    entries.push(entry);
                }
            }
        }
    }
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

/// Walks `dir` (recursively) for `.desktop` files, pairing each path with its
/// spec id: the relative path with `/` folded to `-` (`foo/bar.desktop` is
/// `foo-bar`), the id the spec's desktop-file-id scheme defines.
fn collect_desktop_files(dir: &Path, prefix: &str, files: &mut Vec<(PathBuf, String)>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for item in read.filter_map(|item| item.ok()) {
        let path = item.path();
        let name = item.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            let sub_prefix = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}-{name}")
            };
            collect_desktop_files(&path, &sub_prefix, files);
        } else if path.extension().is_some_and(|ext| ext == "desktop") {
            let stem = name.strip_suffix(".desktop").unwrap_or(&name).to_string();
            let id = if prefix.is_empty() {
                stem
            } else {
                format!("{prefix}-{stem}")
            };
            files.push((path, id));
        }
    }
}

/// The default XDG data dir list, in priority order.
pub fn xdg_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("XDG_DATA_HOME") {
        if !home.is_empty() {
            dirs.push(PathBuf::from(home));
        }
    } else if let Ok(home) = std::env::var("HOME") {
        dirs.push(Path::new(&home).join(".local/share"));
    }
    if let Ok(system) = std::env::var("XDG_DATA_DIRS") {
        dirs.extend(
            system
                .split(':')
                .filter(|d| !d.is_empty())
                .map(PathBuf::from),
        );
    } else {
        dirs.push(PathBuf::from("/usr/local/share"));
        dirs.push(PathBuf::from("/usr/share"));
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "riode-desktop-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join("applications")).expect("mkdir");
        dir
    }

    const SAMPLE: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox %u\n";

    #[test]
    fn a_scan_finds_launchable_entries_sorted_by_name() {
        let dir = temp_dir("scan");
        fs::write(dir.join("applications/firefox.desktop"), SAMPLE).expect("write");
        fs::write(
            dir.join("applications/broken.desktop"),
            "[Desktop Entry]\nName=Broken\nNoDisplay=true\n",
        )
        .expect("write");
        let entries = scan(std::slice::from_ref(&dir), "C");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "firefox");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_first_data_dir_wins_on_duplicate_ids() {
        let first = temp_dir("first");
        let second = temp_dir("second");
        fs::write(first.join("applications/same.desktop"), SAMPLE).expect("write");
        fs::write(
            second.join("applications/same.desktop"),
            "[Desktop Entry]\nName=Other\nExec=other\n",
        )
        .expect("write");
        let entries = scan(&[first.clone(), second.clone()], "C");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Firefox");
        fs::remove_dir_all(&first).ok();
        fs::remove_dir_all(&second).ok();
    }

    #[test]
    fn a_sync_event_replaces_the_list() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let head = DesktopEntries::new(Rc::clone(&rt));
        head.handle(&DesktopEvent::Synced(vec![]));
        assert!(head.all().get().is_empty());
        assert!(head.availability().available().get());
        assert!(head.availability().ready().get());
    }
}
