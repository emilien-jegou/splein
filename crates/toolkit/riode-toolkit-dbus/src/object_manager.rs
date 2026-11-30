// Responsibility: An org.freedesktop.DBus.ObjectManager watch as reactive state.
//
// The UPower/BlueZ pattern: one initial `GetManagedObjects`, then
// `InterfacesAdded`/`InterfacesRemoved` applied on the reactive thread through
// a [`Bridge`]. DBus work runs on a backend thread; the objects resolve on the
// reactive thread only.

use crate::connection::{BusKind, DBusConnection};
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{pump, Availability, Bridge, BridgeSender, HookError};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::thread;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// One ObjectManager watch: managed objects as reactive state.
#[derive(Clone)]
pub struct ObjectManager {
    objects: Signal<ManagedObjects>,
    availability: Availability,
}

/// Objects of one service: path → interface → properties.
pub type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// Backend events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug)]
pub enum ObjectEvent {
    /// The initial `GetManagedObjects` landed; `ready` follows.
    Sync(ManagedObjects),
    /// One object gained interfaces (or gained properties of new interfaces).
    Added(OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>),
    /// One object lost interfaces.
    Removed(OwnedObjectPath, Vec<String>),
    /// One object's properties changed on one interface (a `PropertiesChanged`
    /// relayed from the tree's namespace). Merged in, never a replace: the
    /// changed map carries only the properties the daemon named.
    Changed(OwnedObjectPath, String, HashMap<String, OwnedValue>),
    /// The daemon went away; the hook degrades to unavailable.
    Gone,
}

impl ObjectManager {
    /// Subscribes to one DBus ObjectManager tree on the given bus.
    pub fn subscribe(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        kind: BusKind,
        destination: &str,
        path: &str,
    ) -> Self {
        match DBusConnection::connect(kind) {
            Ok(conn) => Self::subscribe_conn(runtime, &conn, destination, path),
            Err(_) => {
                // The bus itself is absent: the degraded head, no backend thread.
                let head = Self {
                    objects: Signal::new(Rc::clone(&runtime), ManagedObjects::new()),
                    availability: Availability::degraded(runtime),
                };
                head.handle(&ObjectEvent::Gone);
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
    ) -> Self {
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let objects = Signal::new(Rc::clone(&runtime), ManagedObjects::new());
        let apply = Rc::new(apply_events(objects, availability.clone()));
        bridge.on_event(move |event| apply(event));
        // Keep the bridge drainable by the host's pump_all: without a
        // registration the receiver dies with this scope and every later
        // event is dropped.
        pump::register(&runtime, Rc::new(move || bridge.pump()));
        spawn_collector(sender, conn.clone(), destination, path);
        Self {
            objects,
            availability,
        }
    }

    /// Applies one backend event directly (tests; custom collectors).
    pub fn handle(&self, event: &ObjectEvent) {
        apply_event(self.objects, self.availability.clone(), event)
    }

    /// An empty watch with no backend thread: the caller feeds events through
    /// [`ObjectManager::handle`] (tests; manual collectors).
    pub fn detached(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            objects: Signal::new(Rc::clone(&runtime), ManagedObjects::new()),
            availability: Availability::new(runtime),
        }
    }

    /// The managed objects, live.
    pub fn objects(&self) -> Signal<ManagedObjects> {
        self.objects
    }

    /// The availability head: daemon presence + initial sync.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }
}

fn apply_events(
    objects: Signal<ManagedObjects>,
    availability: Availability,
) -> impl Fn(&ObjectEvent) + 'static {
    move |event| apply_event(objects, availability.clone(), event)
}

fn apply_event(objects: Signal<ManagedObjects>, availability: Availability, event: &ObjectEvent) {
    match event {
        ObjectEvent::Sync(map) => {
            objects.set(map.clone());
            availability.set_available(true);
        }
        ObjectEvent::Added(path, interfaces) => {
            // InterfacesAdded carries full state per interface, and can name a
            // path that already exists (BlueZ adds an interface to a live
            // object): merge per interface, never replace the whole object.
            let mut current = objects.get();
            let object = current.entry(path.clone()).or_default();
            for (interface, properties) in interfaces {
                object.insert(interface.clone(), properties.clone());
            }
            objects.set(current);
        }
        ObjectEvent::Removed(path, interfaces) => {
            let mut current = objects.get();
            if let Some(entry) = current.get_mut(path) {
                for interface in interfaces {
                    entry.remove(interface);
                }
                if entry.is_empty() {
                    current.remove(path);
                }
            }
            objects.set(current);
        }
        ObjectEvent::Changed(path, interface, changed) => {
            // Merge per-interface/per-property: the change map carries only the
            // properties the daemon named, so replacing here would drop every
            // other interface and every unchanged property of the object.
            let mut current = objects.get();
            let object = current.entry(path.clone()).or_default();
            let interface_map = object.entry(interface.clone()).or_default();
            for (name, value) in changed {
                interface_map.insert(name.clone(), value.clone());
            }
            objects.set(current);
        }
        ObjectEvent::Gone => {
            // The daemon is gone; its objects are no longer valid.
            objects.set(ManagedObjects::new());
            availability.set_available(false);
        }
    }
}

/// The backend thread: wait for the daemon, subscribe, GetManagedObjects, then
/// relay tree events for as long as the stream lives.
fn spawn_collector(sender: BridgeSender<ObjectEvent>, conn: DBusConnection, destination: &str, path: &str) {
    let destination = destination.to_string();
    let path = path.to_string();
    thread::spawn(move || {
        // A daemon that starts after the hook is picked up here; no daemon
        // (or a dead connection) degrades the hook.
        if !conn.wait_for_name(&destination) {
            sender.emit(ObjectEvent::Gone);
            return;
        }
        // One rule, every tree event, registered before the initial
        // GetManagedObjects: `InterfacesAdded`/`InterfacesRemoved` and the
        // `PropertiesChanged` relay (the BlueZ gotcha — property updates ride
        // `org.freedesktop.DBus.Properties` on each object's own path, not the
        // object-manager signals) all queue on this stream, so nothing in the
        // sync window is lost. Dispatch is by header member.
        let Ok(stream) = events_stream(&conn, &destination, &path) else {
            sender.emit(ObjectEvent::Gone);
            return;
        };
        collect_objects(&conn, &sender, &destination, &path);
        relay_events(&conn, &sender, &destination, stream);
        // The stream ended: the daemon or the connection is gone.
        sender.emit(ObjectEvent::Gone);
    });
}

fn events_stream(conn: &DBusConnection, destination: &str, path: &str) -> Result<zbus::blocking::MessageIterator, HookError> {
    let mut builder = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path_namespace(path)
        .expect("valid path");
    // Match rules are a bus-daemon feature; on p2p the peer is the only
    // possible sender, so the filter would be vacuous anyway.
    if !conn.is_p2p() {
        builder = builder.sender(destination).expect("valid sender");
    }
    zbus::blocking::MessageIterator::for_match_rule(builder.build(), conn.raw(), None).map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "event stream: {e}");
        HookError::Backend(format!("event stream: {e}"))
    })
}

fn collect_objects(conn: &DBusConnection, sender: &BridgeSender<ObjectEvent>, destination: &str, path: &str) {
    let Ok(proxy) = manager_proxy(conn, destination, path) else {
        return;
    };
    match proxy.call::<_, _, ManagedObjects>("GetManagedObjects", &()) {
        Ok(objects) => sender.emit(ObjectEvent::Sync(objects)),
        Err(error) => tracing::warn!(target: "riode::toolkit", "get_managed_objects: {error}"),
    }
}

fn relay_events(conn: &DBusConnection, sender: &BridgeSender<ObjectEvent>, destination: &str, stream: zbus::blocking::MessageIterator) {
    for message in stream {
        // A malformed frame degrades one signal, never the watch: skip it.
        let Ok(message) = message else { continue };
        let Some(member) = message.header().member().map(|m| m.to_string()) else { continue };
        let event = match member.as_str() {
            "InterfacesAdded" => parse_added(&message),
            "InterfacesRemoved" => parse_removed(&message),
            "PropertiesChanged" => parse_changed(conn, destination, &message),
            _ => None, // another signal in the namespace; not ours to relay
        };
        if let Some(event) = event {
            sender.emit(event);
        }
    }
}

fn parse_added(message: &zbus::message::Message) -> Option<ObjectEvent> {
    // InterfacesAdded(o path, a{sa{sv}} interfaces) — full interface state.
    let (path, interfaces) = message
        .body()
        .deserialize::<(OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>)>()
        .ok()?;
    Some(ObjectEvent::Added(path, interfaces))
}

fn parse_removed(message: &zbus::message::Message) -> Option<ObjectEvent> {
    // InterfacesRemoved(o path, as interfaces)
    let (path, interfaces) = message.body().deserialize::<(OwnedObjectPath, Vec<String>)>().ok()?;
    Some(ObjectEvent::Removed(path, interfaces))
}

fn parse_changed(conn: &DBusConnection, destination: &str, message: &zbus::message::Message) -> Option<ObjectEvent> {
    // PropertiesChanged(s interface, a{sv} changed_properties, as invalidated)
    let (interface, mut changed, invalidated) = message
        .body()
        .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        .ok()?;
    let path = message.header().path()?.to_string();
    // Invalidated properties are re-read, never guessed: the spec withholds
    // the value, so a stale reading must not survive in the tree.
    for name in invalidated {
        if let Some(value) = fetch_property(conn, destination, &path, &interface, &name) {
            changed.insert(name, value);
        }
    }
    if changed.is_empty() {
        return None;
    }
    let Ok(path) = OwnedObjectPath::try_from(path) else {
        return None;
    };
    Some(ObjectEvent::Changed(path, interface, changed))
}

/// Reads one property through `org.freedesktop.DBus.Properties.Get`.
fn fetch_property(conn: &DBusConnection, destination: &str, path: &str, interface: &str, name: &str) -> Option<OwnedValue> {
    let properties = "org.freedesktop.DBus.Properties".to_string();
    let proxy = zbus::blocking::Proxy::new_owned(conn.raw().clone(), destination.to_string(), path.to_string(), properties).ok()?;
    proxy.call::<_, _, OwnedValue>("Get", &(interface, name)).ok()
}

fn manager_proxy(conn: &DBusConnection, destination: &str, path: &str) -> Result<zbus::blocking::Proxy<'static>, HookError> {
    let manager = "org.freedesktop.DBus.ObjectManager".to_string();
    zbus::blocking::Proxy::new_owned(conn.raw().clone(), destination.to_string(), path.to_string(), manager).map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "object manager proxy: {e}");
        HookError::Backend(format!("object manager proxy: {e}"))
    })
}
