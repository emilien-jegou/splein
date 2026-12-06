// Responsibility: Facade of riode-toolkit-tray — the StatusNotifier host side hooks.

mod host;
mod item;
mod menu;
mod menu_entry;
mod menu_wire;
mod types;
mod watcher;

pub use host::{Tray, TrayEvent};
pub use item::{parse_address, TrayItem, DEFAULT_PATH, ITEM_INTERFACE};
pub use menu::{DBusMenu, MenuEvent, MENU_INTERFACE};
pub use menu_entry::MenuEntry;
pub use menu_wire::parse_layout;
pub use types::{TrayCategory, TrayPixmap, TrayStatus, TrayToolTip};
pub use watcher::{serve_fallback_watcher, WatcherState};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{Bridge, BridgeSender, Subscription};
use riode_toolkit_dbus::{BusKind, DBusConnection};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

/// The tray as reactive state. Registers this process as a
/// `StatusNotifierHost` with the bus's watcher; with no bus (or no watcher)
/// the head is inert and events feed through [`Tray::handle`] only.
///
/// The watcher conversation runs on one backend thread: a unique
/// `org.kde.StatusNotifierHost-<pid>-<ts>` name, `RegisterStatusNotifierHost`,
/// the initial `RegisteredStatusNotifierItems`, then the watcher's
/// Registered/Unregistered signals.
/// The tray, as a bar would read it:
///
/// ```rust,no_run
/// use riode_toolkit_tray::use_tray;
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let tray = use_tray(runtime);
///
/// for item in tray.items().get() {
///     item.title();              // the item's reactive fields
/// }
/// tray.addresses().get();        // watcher addresses, including syncing items
/// ```
pub fn use_tray(runtime: Rc<RefCell<ReactiveRuntime>>) -> Tray {
    let tray = Tray::new(Rc::clone(&runtime));
    match session_connection() {
        Some(conn) => {
            let (bridge, sender) = Bridge::channel();
            let apply = {
                let tray = tray.clone();
                move |event: &TrayEvent| tray.handle(event)
            };
            bridge.on_event(apply);
            let lease = Subscription::new(&runtime, Rc::new(move || bridge.pump()));
            std::thread::Builder::new()
                .name("riode-tray-host".into())
                .spawn(move || run_watcher(&conn, sender))
                .expect("spawn tray watcher thread");
            tray.with_lease(lease)
        }
        None => {
            tray.handle(&TrayEvent::Gone);
            tray
        }
    }
}

/// The shared session connection, connected once for the whole crate.
pub(crate) fn session_connection() -> Option<DBusConnection> {
    static CONN: OnceLock<Option<DBusConnection>> = OnceLock::new();
    CONN.get_or_init(|| DBusConnection::connect(BusKind::Session).ok())
        .clone()
}

/// Backoff before retrying a watcher that went away.
const RECONNECT_BACKOFF: std::time::Duration = std::time::Duration::from_secs(2);

/// The watcher conversation on a backend thread. Blocks forever: one session
/// with the watcher at a time, and on `Gone` a backed-off retry (the watcher
/// may have restarted).
fn run_watcher(conn: &DBusConnection, sender: BridgeSender<TrayEvent>) {
    let host = format!(
        "org.kde.StatusNotifierHost-{pid}-{ts}",
        pid = std::process::id(),
        ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default(),
    );
    loop {
        watch_once(conn, &host, &sender);
        sender.emit(TrayEvent::Gone);
        std::thread::sleep(RECONNECT_BACKOFF);
    }
}

/// One session with the watcher: register, read the initial item property,
/// then stream the registration signals. Returns when the watcher goes away.
fn watch_once(conn: &DBusConnection, host: &str, sender: &BridgeSender<TrayEvent>) {
    // No watcher on the bus (non-KDE session): become one, then host up as
    // usual — items register against us directly.
    if !conn.name_available(WATCHER_NAME).unwrap_or(true) {
        serve_fallback_watcher(conn);
    }
    let Ok(proxy) = zbus::blocking::Proxy::new_owned(
        conn.raw().clone(),
        WATCHER_NAME.to_string(),
        WATCHER_PATH.to_string(),
        WATCHER_INTERFACE.to_string(),
    ) else {
        return;
    };
    if proxy
        .call_noreply("RegisterStatusNotifierHost", &host)
        .is_err()
    {
        tracing::warn!(target: "riode::toolkit", "tray: host registration failed");
    }
    // The signal subscription goes up BEFORE the initial read: an item
    // registering in between is buffered in the stream (a duplicate of the
    // snapshot, deduped by the head) instead of being lost.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(WATCHER_NAME)
        .expect("valid sender")
        .interface(WATCHER_INTERFACE)
        .expect("valid interface")
        .build();
    let Ok(stream) = zbus::blocking::MessageIterator::for_match_rule(rule, conn.raw(), None) else {
        return;
    };
    // Initial items — `RegisteredStatusNotifierItems` is a PROPERTY, not a
    // method; read it through `org.freedesktop.DBus.Properties.Get`.
    match proxy.get_property::<Vec<String>>("RegisteredStatusNotifierItems") {
        Ok(items) => sender.emit(TrayEvent::RegisteredMany(items)),
        Err(error) => tracing::warn!(target: "riode::toolkit", "tray: initial items: {error}"),
    }
    for message in stream {
        let Ok(message) = message else { continue };
        let member = message
            .header()
            .member()
            .map(|m| m.to_string())
            .unwrap_or_default();
        let address: Vec<String> = message.body().deserialize().unwrap_or_default();
        match (member.as_str(), address.into_iter().next()) {
            ("StatusNotifierItemRegistered", Some(address)) => {
                sender.emit(TrayEvent::Registered(address));
            }
            ("StatusNotifierItemUnregistered", Some(address)) => {
                sender.emit(TrayEvent::Unregistered(address));
            }
            _ => continue,
        }
    }
    // The stream ended: the watcher (or the bus) is gone; the caller retries.
}

/// The bus's tray watcher (KDE protocol).
pub const WATCHER_NAME: &str = "org.kde.StatusNotifierWatcher";
/// The object path a fallback watcher is served at.
pub const WATCHER_PATH: &str = "/StatusNotifierWatcher";
/// The interface name a fallback watcher implements.
pub const WATCHER_INTERFACE: &str = "org.kde.StatusNotifierWatcher";
