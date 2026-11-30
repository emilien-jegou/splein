// Responsibility: A DBus object's properties as reactive state — GetAll then PropertiesChanged.
//
// The quickshell pattern is built in: property changes arriving before the
// initial `GetAll` lands are buffered (nothing is delivered before `ready`),
// so a reader never sees a changed value from a state the sync has not yet
// revealed. DBus work runs on a backend thread and marshals through a
// [`Bridge`]; signals resolve on the reactive thread only.

use crate::connection::{BusKind, DBusConnection};
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge, BridgeSender};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::thread;
use zbus::zvariant::OwnedValue;

/// One property group: a DBus object's properties as reactive state.
#[derive(Clone)]
pub struct PropertyGroup {
    properties: Signal<Option<HashMap<String, OwnedValue>>>,
    availability: Availability,
}

/// Backend events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug)]
pub enum PropertyEvent {
    /// The initial `GetAll` landed; `ready` follows.
    Sync(HashMap<String, OwnedValue>),
    /// A `PropertiesChanged` batch, applied over the synced state.
    Changed(HashMap<String, OwnedValue>),
    /// The daemon went away; the hook degrades to unavailable.
    Gone,
}

impl PropertyGroup {
    /// Subscribes to one DBus object's property set.
    ///
    /// Runs the conversation on a backend thread; properties resolve on the
    /// reactive thread. Changes arriving before the initial `GetAll` lands are
    /// buffered — nothing is delivered before `ready` (the quickshell rule:
    /// their UPower/PipeWire gate on exactly this race).
    pub fn subscribe(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        kind: BusKind,
        destination: &str,
        path: &str,
        interface: &str,
    ) -> Self {
        match DBusConnection::connect(kind) {
            Ok(conn) => Self::subscribe_conn(runtime, &conn, destination, path, interface),
            Err(_) => {
                // The bus itself is absent: the degraded head, no backend thread.
                let head = Self {
                    properties: Signal::new(Rc::clone(&runtime), None),
                    availability: Availability::degraded(runtime),
                };
                head.handle(&PropertyEvent::Gone);
                head
            }
        }
    }

    /// Subscribes over an existing connection (p2p test fixtures, shared buses).
    pub fn subscribe_conn(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        conn: &DBusConnection,
        destination: &str,
        path: &str,
        interface: &str,
    ) -> Self {
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let properties = Signal::new(Rc::clone(&runtime), None);
        let apply = Rc::new(apply_events(properties, availability.clone()));
        bridge.on_event(move |event| apply(event));
        spawn_collector(sender, conn, destination, path, interface);
        Self {
            properties,
            availability,
        }
    }

    /// Applies one backend event directly. Public so tests (and callers with
    /// their own collector) can feed events without the built-in thread.
    pub fn handle(&self, event: &PropertyEvent) {
        apply_event(self.properties, self.availability.clone(), event)
    }

    /// An empty group with no backend thread: the caller feeds events through
    /// [`PropertyGroup::handle`] (tests; manual collectors).
    pub fn detached(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            properties: Signal::new(Rc::clone(&runtime), None),
            availability: Availability::new(runtime),
        }
    }

    /// The property map, `None` until the initial `GetAll` lands.
    pub fn properties(&self) -> Signal<Option<HashMap<String, OwnedValue>>> {
        self.properties
    }

    /// Reads one property, deserializing from the DBus value.
    pub fn get<T: TryFrom<OwnedValue> + 'static>(&self, name: &str) -> Option<T> {
        let map = self.properties.get()?;
        map.get(name)?.clone().try_into().ok()
    }

    /// The availability head: daemon presence + initial sync.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }
}

fn apply_events(
    properties: Signal<Option<HashMap<String, OwnedValue>>>,
    availability: Availability,
) -> impl Fn(&PropertyEvent) + 'static {
    move |event| apply_event(properties, availability.clone(), event)
}

fn apply_event(
    properties: Signal<Option<HashMap<String, OwnedValue>>>,
    availability: Availability,
    event: &PropertyEvent,
) {
    match event {
        PropertyEvent::Sync(map) => {
            properties.set(Some(map.clone()));
            availability.set_available(true);
            availability.set_ready(true);
        }
        PropertyEvent::Changed(map) => {
            let mut current = match properties.get() {
                Some(current) => current,
                None => return, // buffered: the sync has not landed yet
            };
            for (name, value) in map {
                current.insert(name.clone(), value.clone());
            }
            properties.set(Some(current));
        }
        PropertyEvent::Gone => {
            // The daemon is gone; its state is no longer valid. Clear the map
            // so a stale value never survives a reconnection boundary — the
            // next sync repopulates from the daemon's own answer.
            properties.set(None);
            availability.set_available(false);
            availability.set_ready(false);
        }
    }
}

/// The backend thread: GetAll, then the PropertiesChanged stream, forever.
fn spawn_collector(
    sender: BridgeSender<PropertyEvent>,
    conn: &DBusConnection,
    destination: &str,
    path: &str,
    interface: &str,
) {
    let destination = destination.to_string();
    let path = path.to_string();
    let interface = interface.to_string();
    let conn_owned = conn.clone();
    thread::spawn(move || {
        let conn = conn_owned;
        if conn.is_p2p() || conn.name_available(&destination).unwrap_or(false) {
            collect_sync(&conn, &sender, &destination, &path, &interface);
            collect_changes(&conn, &sender, &destination, &path, &interface);
        }
        sender.emit(PropertyEvent::Gone);
    });
}

fn collect_sync(
    conn: &DBusConnection,
    sender: &BridgeSender<PropertyEvent>,
    destination: &str,
    path: &str,
    interface: &str,
) {
    let proxy = match blocking_proxy(conn, destination, path, interface) {
        Ok(proxy) => proxy,
        Err(_) => return,
    };
    match proxy.call::<_, _, HashMap<String, OwnedValue>>("GetAll", &(interface)) {
        Ok(all) => sender.emit(PropertyEvent::Sync(all)),
        Err(error) => tracing::warn!(target: "riode::toolkit", "get_all: {error}"),
    }
}

fn collect_changes(
    conn: &DBusConnection,
    sender: &BridgeSender<PropertyEvent>,
    destination: &str,
    path: &str,
    interface: &str,
) {
    let proxy = match blocking_proxy(conn, destination, path, interface) {
        Ok(proxy) => proxy,
        Err(_) => return,
    };
    let stream = match proxy.receive_signal("PropertiesChanged") {
        Ok(stream) => stream,
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", "change stream: {error}");
            return;
        }
    };
    for message in stream {
        // PropertiesChanged(s interface, a{sv} changed_properties, as invalidated)
        let parsed: Result<(String, HashMap<String, OwnedValue>, Vec<String>), _> =
            message.body().deserialize();
        match parsed {
            Ok((emitted, changed, _invalidated)) if emitted == interface => {
                sender.emit(PropertyEvent::Changed(changed));
            }
            Ok(_) => continue, // another interface's change on the same object
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "change body: {error}");
                return;
            }
        }
    }
}

fn blocking_proxy(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
    interface: &str,
) -> Result<zbus::blocking::Proxy<'static>, riode_toolkit_common::HookError> {
    zbus::blocking::Proxy::new_owned(
        conn.raw().clone(),
        destination.to_string(),
        path.to_string(),
        interface.to_string(),
    )
    .map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "proxy: {e}");
        riode_toolkit_common::HookError::Backend(format!("proxy: {e}"))
    })
}
