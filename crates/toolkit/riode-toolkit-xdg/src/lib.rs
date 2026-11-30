// Responsibility: Facade of riode-toolkit-xdg — portal appearance and trash.

mod portal;
mod trash;
mod types;

pub use portal::{read_appearance, watch_settings, PortalSettings, APPEARANCE_NS};
pub use trash::{Trash, TrashEntry};
pub use types::{Appearance, ColorScheme, XdgEvent};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{pump, Bridge};
use std::cell::RefCell;
use std::rc::Rc;

/// A fresh portal-settings head, live over the session bus. Without the
/// portal the head degrades (`available == false`) — the shell then falls
/// back to a hardcoded light theme.
pub fn use_portal_settings(runtime: Rc<RefCell<ReactiveRuntime>>) -> PortalSettings {
    let head = PortalSettings::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::channel();
    bridge.on_event({
        let head = head.clone();
        move |event: &XdgEvent| head.handle(event)
    });
    // Keep the bridge alive and register its drain, or the portal's events
    // would queue into a dropped receiver and the head would never see them.
    pump::register(&runtime, Rc::new(move || bridge.pump()));
    std::thread::Builder::new()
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
        })
        .expect("spawn xdg portal backend");
    head
}

/// The home trash, as plain operations (the shell wraps them in its own
/// reactive state; trashing is a command, not a subscription).
///
/// ```rust,no_run
/// use riode_toolkit_xdg::{use_portal_settings, Trash};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let portal = use_portal_settings(runtime);
/// portal.color_scheme().get();       // the user's dark/light preference
///
/// let trash = Trash::home();
/// trash.list();                      // Vec<TrashEntry>, oldest-last filename order
/// trash.empty();                     // or restore(entry), trash(path)
/// ```
pub use trash::Trash as HomeTrash;
