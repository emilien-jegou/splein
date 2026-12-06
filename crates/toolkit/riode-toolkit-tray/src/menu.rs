// Responsibility: The com.canonical.dbusmenu client — layout as reactive state, events as verbs.

use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{Availability, Bridge, BridgeSender, Subscription};
use riode_toolkit_dbus::{BusKind, DBusConnection, WatchStop, WatchedMessages};
use std::cell::RefCell;
use std::rc::Rc;
use std::thread;

/// The DBusMenu interface name (spec: libdbusmenu's dbus-menu.xml).
pub const MENU_INTERFACE: &str = "com.canonical.dbusmenu";

/// One menu entry, recursively. The wire's properties we care about are the
/// ones every real tray menu actually sets (quickshell's set, minus their
/// image plumbing): label/enabled/visible/icon/toggle/separator/submenu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuEntry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub is_separator: bool,
    pub icon_name: String,
    /// `Some(state)` for checkmark/radio entries: true checked, false
    /// unchecked, `None` indeterminate (the wire's -1).
    pub toggle: Option<Option<bool>>,
    pub submenu: Vec<MenuEntry>,
}

impl MenuEntry {
    /// Depth-first search by id (ids are unique per menu).
    pub fn find(&self, id: i32) -> Option<&MenuEntry> {
        if self.id == id {
            return Some(self);
        }
        self.submenu.iter().find_map(|child| child.find(id))
    }

    /// Flattened visible entries, for simple row renderers.
    pub fn visible_items(&self) -> Vec<&MenuEntry> {
        let mut items = Vec::new();
        for child in &self.submenu {
            if child.visible {
                items.push(child);
                items.extend(child.visible_items());
            }
        }
        items
    }
}

/// Menu backend events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug)]
pub enum MenuEvent {
    /// A full layout landed (initial sync and every refetch).
    Layout(Vec<MenuEntry>),
    /// The menu went away; the head degrades.
    Gone,
}

/// One DBusMenu: the menu tree of one tray item, as reactive state. The wire
/// pushes updates through `LayoutUpdated`/`ItemsPropertiesUpdated` — any of
/// them triggers a full refetch (simple, and what small menus deserve).
#[derive(Clone)]
pub struct DBusMenu {
    bus: String,
    path: String,
    root: Signal<Option<MenuEntry>>,
    availability: Availability,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<Subscription>,
    /// The collector's stop flag, stopped when the last clone of the head drops.
    _stop: Rc<MenuStop>,
}

/// Stops a menu's collector thread when the last clone of the head goes.
///
/// Without it the thread parks on its signal stream until the peer speaks, which
/// for an unregistered tray item is never: a thread and a bus match rule per
/// dead menu, for the connection's lifetime.
struct MenuStop(WatchStop);

impl Drop for MenuStop {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl DBusMenu {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: tests feed [`MenuEvent`]s through [`DBusMenu::handle`].
    /// Without a bus/path the verbs are inert.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            bus: String::new(),
            path: String::new(),
            root: Signal::new(Rc::clone(&runtime), None),
            availability: Availability::new(runtime),
            _stop: Rc::new(MenuStop(WatchStop::default())),
        }
    }

    /// Subscribes to an item's menu over an existing connection: initial
    /// `GetLayout`, then a refetch on every menu signal.
    pub fn subscribe(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        conn: &DBusConnection,
        bus: &str,
        path: &str,
    ) -> DBusMenu {
        let mut head = Self::new(runtime);
        head.bus = bus.to_string();
        head.path = path.to_string();
        let head = head;
        let (bridge, sender) = Bridge::channel();
        let apply = {
            let head = head.clone();
            move |event: &MenuEvent| head.handle(event)
        };
        bridge.on_event(apply);
        let runtime = head.root.runtime();
        let lease = Subscription::new(&runtime, Rc::new(move || bridge.pump()));
        let conn = conn.clone();
        let bus = bus.to_string();
        let path = path.to_string();
        let stop = head.collector_stop();
        thread::spawn(move || run_collector(&conn, &bus, &path, sender, stop));
        head.with_lease(lease)
    }

    /// Subscribes on the session bus directly (the common case).
    pub fn subscribe_session(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        bus: &str,
        path: &str,
    ) -> DBusMenu {
        match DBusConnection::connect(BusKind::Session) {
            Ok(conn) => Self::subscribe(runtime, &conn, bus, path),
            Err(_) => {
                let head = Self::new(runtime);
                head.handle(&MenuEvent::Gone);
                head
            }
        }
    }

    /// The root entry (id 0), `None` until the first layout lands.
    pub fn root(&self) -> Signal<Option<MenuEntry>> {
        self.root
    }

    /// The collector's stop flag, and the head's guard on it.
    fn collector_stop(&self) -> WatchStop {
        self._stop.0.clone()
    }

    /// Whether the menu's DBusMenu peer is reachable.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &MenuEvent) {
        match event {
            MenuEvent::Layout(entries) => {
                let root = MenuEntry {
                    id: 0,
                    submenu: entries.clone(),
                    ..MenuEntry::default()
                };
                self.root.set(Some(root));
                self.availability.set_available(true);
                self.availability.set_ready(true);
            }
            MenuEvent::Gone => {
                self.root.set(None);
                self.availability.set_available(false);
                self.availability.set_ready(false);
            }
        }
    }

    /// Sends a menu event (`clicked`/`opened`/`closed`) for one entry, on a
    /// backend thread; fire-and-forget by design.
    pub fn send_event(&self, id: i32, event: &str) {
        if self.bus.is_empty() {
            return;
        }
        let bus = self.bus.clone();
        let path = self.path.clone();
        let event = event.to_string();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as u32)
            .unwrap_or_default();
        thread::spawn(move || {
            let data = zbus::zvariant::Value::new(0u32);
            call_on_session(&bus, &path, "Event", &(id, event, data, timestamp));
        });
    }

    /// Triggers (`clicked`) one entry — the user picked it.
    pub fn trigger(&self, id: i32) {
        self.send_event(id, "clicked");
    }

    /// The spec's open-time refresh: `AboutToShow(id)` asks whether the
    /// submenu changed. Fire-and-forget; the resulting signals drive the
    /// refetch through the collector.
    pub fn about_to_show(&self, id: i32) {
        if self.bus.is_empty() {
            return;
        }
        let bus = self.bus.clone();
        let path = self.path.clone();
        thread::spawn(move || call_on_session(&bus, &path, "AboutToShow", &(id,)));
    }
}

fn call_on_session<T>(bus: &str, path: &str, method: &str, body: &T)
where
    T: serde::Serialize + zbus::zvariant::DynamicType,
{
    let Ok(conn) = DBusConnection::connect(BusKind::Session) else {
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new_owned(
        conn.raw().clone(),
        bus.to_string(),
        path.to_string(),
        MENU_INTERFACE.to_string(),
    ) else {
        return;
    };
    if let Err(error) = proxy.call_noreply(method, body) {
        tracing::warn!(target: "riode::toolkit", "dbusmenu {method}: {error}");
    }
}

/// The collector: initial layout, then refetch on any menu signal. Blocks
/// forever while the menu lives.
fn run_collector(
    conn: &DBusConnection,
    bus: &str,
    path: &str,
    sender: BridgeSender<MenuEvent>,
    stop: WatchStop,
) {
    if !conn.is_p2p() && !conn.name_available(bus).unwrap_or(false) {
        sender.emit(MenuEvent::Gone);
        return;
    }
    fetch_layout(conn, bus, path, &sender);
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(bus)
        .expect("valid sender")
        .interface(MENU_INTERFACE)
        .expect("valid interface")
        .path(path)
        .expect("valid path")
        .build();
    let mut messages = match WatchedMessages::new(conn, rule, stop) {
        Ok(messages) => messages,
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", "menu watch: {error}");
            sender.emit(MenuEvent::Gone);
            return;
        }
    };
    while let Some(message) = messages.next_message() {
        let member = message
            .header()
            .member()
            .map(|m| m.to_string())
            .unwrap_or_default();
        if matches!(member.as_str(), "LayoutUpdated" | "ItemsPropertiesUpdated") {
            fetch_layout(conn, bus, path, &sender);
        }
    }
    // A stopped watch is a head that went away: it already degraded itself, so
    // a `Gone` here would only re-clear what it cleared.
    if !messages.is_stopped() {
        sender.emit(MenuEvent::Gone);
    }
}

/// One `GetLayout(0, -1, [])` — the full tree — marshalled through the bridge.
fn fetch_layout(conn: &DBusConnection, bus: &str, path: &str, sender: &BridgeSender<MenuEvent>) {
    let Ok(proxy) = zbus::blocking::Proxy::new_owned(
        conn.raw().clone(),
        bus.to_string(),
        path.to_string(),
        MENU_INTERFACE.to_string(),
    ) else {
        return;
    };
    let result: Result<(u32, zbus::zvariant::OwnedValue), _> =
        proxy.call("GetLayout", &(0i32, -1i32, Vec::<String>::new()));
    match result {
        Ok((_revision, layout)) => match parse_layout(&layout) {
            Some(entries) => sender.emit(MenuEvent::Layout(entries)),
            None => tracing::warn!(target: "riode::toolkit", "dbusmenu: unparsable layout"),
        },
        Err(error) => tracing::warn!(target: "riode::toolkit", "GetLayout: {error}"),
    }
}

use crate::menu_wire::parse_layout;
