// Responsibility: Facade of riode-toolkit-desktop — desktop entries and icons.

mod entry;
mod head;
mod icons;

pub use entry::{expand_exec, parse, AppEntry, DesktopAction};
pub use head::{scan, xdg_data_dirs, DesktopEntries, DesktopEvent};
pub use icons::IconTheme;

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{Subscription, Bridge};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// How often the XDG data dirs are rescanned.
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// The system icon-theme root: the last entry in the freedesktop search order.
///
/// Kept for callers that want one directory explicitly; [`use_icon_theme`] searches
/// every `$XDG_DATA_DIRS` entry first, which is where a user's own themes live.
pub const ICONS_ROOT: &str = "/usr/share/icons";

/// Every `icons/` directory the freedesktop icon spec searches, in priority order.
pub fn xdg_icon_dirs() -> Vec<PathBuf> {
    xdg_data_dirs()
        .into_iter()
        .map(|dir| dir.join("icons"))
        .collect()
}

/// A fresh desktop-entries head, live over the XDG data dirs. Events feed
/// through [`DesktopEntries::handle`] — tests drive it directly.
pub fn use_desktop_entries(runtime: Rc<RefCell<ReactiveRuntime>>) -> DesktopEntries {
    // The locale the toolkit already detects, not `"C"`: with the hardcoded `C` the
    // menu read `Name=` and never `Name[fr]=`, so a localised desktop showed an
    // English menu while `riode-toolkit-intl` sat next door unused.
    let locale = riode_toolkit_intl::Locale::detect().tag();
    use_desktop_entries_at(runtime, xdg_data_dirs(), &locale)
}

/// [`use_desktop_entries`] with explicit dirs and locale (tests, sandboxes).
pub fn use_desktop_entries_at(
    runtime: Rc<RefCell<ReactiveRuntime>>,
    dirs: Vec<PathBuf>,
    locale: &str,
) -> DesktopEntries {
    let head = DesktopEntries::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::channel();
    let apply = {
        let head = head.clone();
        move |event: &DesktopEvent| head.handle(event)
    };
    bridge.on_event(apply);
    // The poll thread emits into this bridge for the head's whole life: keep
    // the receiver alive through the pump registry (the pam.rs pattern), so
    // the host's pump drains events into the head.
    let lease_of_pump = Subscription::new(&runtime, Rc::new(move || bridge.pump()));
    let locale = locale.to_string();
    // The poller's lease: it exits when the last handle drops, so a head a
    // component threw away stops scanning instead of polling for the process's
    // whole life.
    let lease = Arc::clone(&head.live);
    thread::Builder::new()
        .name("riode-desktop-entries".into())
        .spawn(move || {
            let mut previous: Option<Vec<AppEntry>> = None;
            loop {
                let entries = scan(&dirs, &locale);
                if previous.as_ref() != Some(&entries) {
                    previous = Some(entries.clone());
                    sender.emit(DesktopEvent::Synced(entries));
                }
                thread::sleep(POLL_INTERVAL);
                if Arc::strong_count(&lease) == 1 {
                    return;
                }
            }
        })
        .expect("spawn desktop entries backend");
    head.with_lease(lease_of_pump)
}

/// The icon theme head: name lookups over the freedesktop icon dirs.
///
/// Desktop entries, as a launcher would use them:
///
/// ```rust,no_run
/// use riode_toolkit_desktop::{use_desktop_entries, use_icon_theme};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let apps = use_desktop_entries(runtime);
///
/// apps.all().get();                  // Vec<AppEntry>, no_display filtered out
/// let firefox = apps.by_id("firefox");
/// if let Some(entry) = firefox {
///     entry.argv(&[]);               // the Exec line expanded to argv
///     entry.action_argv("new-private-window", &[]);
/// }
///
/// let icons = use_icon_theme("breeze-dark");
/// icons.path("firefox");             // Option<PathBuf> for <img>
/// ```
pub fn use_icon_theme(name: &str) -> IconTheme {
    IconTheme::load_over(&xdg_icon_dirs(), name)
}

/// [`use_icon_theme`] with an explicit icons root (tests).
pub fn use_icon_theme_at(icons_root: PathBuf, name: &str) -> IconTheme {
    IconTheme::load(&icons_root, name)
}
