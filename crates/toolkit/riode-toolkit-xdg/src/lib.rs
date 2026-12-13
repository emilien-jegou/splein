// Responsibility: Facade of riode-toolkit-xdg — portal appearance and trash.

mod picker;
mod picker_request;
mod portal;
mod trash;
mod types;
mod uri;

pub use picker::{FileFilter, FilePicker, PickState, Picked, PickerOptions};
pub use uri::file_uri_to_path;
pub use portal::{read_appearance, watch_settings, PortalSettings, APPEARANCE_NS};
mod trash_path;

pub use trash::{Trash, TrashEntry};
pub use trash_path::TrashId;
pub use types::{Appearance, ColorScheme, XdgEvent};

use riode_toolkit_common::{use_runtime, Bridge, Subscription};
use std::rc::Rc;

/// A fresh portal-settings head, live over the session bus. Without the
/// portal the head degrades (`available == false`) — the shell then falls
/// back to a hardcoded light theme.
pub fn use_portal_settings() -> PortalSettings {
    let runtime = use_runtime();
    let head = PortalSettings::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::channel();
    bridge.on_event({
        let head = head.clone();
        move |event: &XdgEvent| head.handle(event)
    });
    // Keep the bridge alive and register its drain, or the portal's events
    // would queue into a dropped receiver and the head would never see them.
    let lease = Subscription::new(&runtime, Rc::new(move || bridge.pump()));
    let fallback = head.clone();
    let spawned = std::thread::Builder::new()
        .name("riode-xdg-portal".into())
        .spawn(move || {
            let Ok(conn) = riode_toolkit_dbus::DBusConnection::connect(
                riode_toolkit_dbus::BusKind::Session,
            ) else {
                sender.emit(XdgEvent::Gone);
                return;
            };
            match read_appearance(&conn) {
                Ok(appearance) => sender.emit(XdgEvent::Appearance(appearance)),
                Err(error) => {
                    tracing::warn!("xdg: portal ReadAll failed: {error}");
                    sender.emit(XdgEvent::Gone);
                    return;
                }
            }
            watch_settings(&conn, sender);
        });
    // A thread the process refuses to start is an environment condition, not a
    // bug: report the portal as gone, and the head degrades like it does when
    // no portal service is on the bus.
    if spawned.is_err() {
        tracing::warn!("xdg: cannot start the portal thread; appearance is unavailable");
        fallback.handle(&XdgEvent::Gone);
    }
    head.with_lease(lease)
}

/// The desktop's own file dialog, live: ask for a file, read what was chosen.
///
/// The dialog is `xdg-desktop-portal`'s, so it looks like every other file dialog on the machine,
/// works inside a Flatpak sandbox, and hands back a path the sandbox would not otherwise let the app
/// read. Without a portal the head degrades: `available()` turns false the first time a dialog cannot
/// run, and `state()` carries a [`Picked::Failed`] with the reason — never a panic, never a silent
/// no-op.
///
/// ```rust,no_run
/// use riode_toolkit_xdg::{PickerOptions, Picked, PickState, use_file_picker};
///
/// let picker = use_file_picker();
/// let choosing = picker.state();
///
/// // on a button
/// picker.open(PickerOptions::new("Open a picture").filter("Images", &["*.png", "*.jpg"]));
///
/// // and wherever the answer matters
/// if let PickState::Answered(Picked::Files(paths)) = choosing.get() {
///     println!("{} chosen", paths.len());
/// }
/// ```
///
/// A save dialog is the same handle: `picker.save(PickerOptions::new("Save as").current_name("notes.txt"))`.
pub fn use_file_picker() -> FilePicker {
    let runtime = use_runtime();
    let head = FilePicker::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::<Picked>::channel();
    bridge.on_event({
        let head = head.clone();
        move |picked: &Picked| head.apply(picked)
    });
    // Keep the bridge alive and register its drain, or the answer queue would be
    // dropped and the head would never hear that the user chose anything.
    let lease = Subscription::new(&runtime, Rc::new(move || bridge.pump()));
    head.with_sender(sender).with_lease(lease)
}

/// The home trash, as plain operations (the shell wraps them in its own
/// reactive state; trashing is a command, not a subscription).
///
/// ```rust,no_run
/// use riode_toolkit_xdg::{use_portal_settings, Trash};
///
/// // In a component body: the hook finds the runtime the body runs on.
/// let portal = use_portal_settings();
/// portal.color_scheme().get();       // the user's dark/light preference
///
/// let Ok(trash) = Trash::home() else { return }; // no HOME, no home trash
/// trash.list();                      // Vec<TrashEntry>, oldest-last id order
/// trash.empty();                     // or restore(&entry.id), trash(path)
/// ```
pub use trash::Trash as HomeTrash;
