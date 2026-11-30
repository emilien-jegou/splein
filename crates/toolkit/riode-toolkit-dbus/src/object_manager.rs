// Responsibility: An org.freedesktop.DBus.ObjectManager watch as reactive state.
//
// The UPower/BlueZ pattern: one initial `GetManagedObjects`, then
// `InterfacesAdded`/`InterfacesRemoved` applied on the reactive thread through
// a [`Bridge`]. DBus work runs on a backend thread; the objects resolve on the
// reactive thread only.

use crate::connection::{BusKind, DBusConnection};
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge, BridgeSender};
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
            let mut current = objects.get();
            current.insert(path.clone(), interfaces.clone());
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
        ObjectEvent::Gone => {
            // The daemon is gone; its objects are no longer valid.
            objects.set(ManagedObjects::new());
            availability.set_available(false);
        }
    }
}

/// The backend thread: GetManagedObjects, then the add/remove streams, forever.
fn spawn_collector(
    sender: BridgeSender<ObjectEvent>,
    conn: DBusConnection,
    destination: &str,
    path: &str,
) {
    let destination = destination.to_string();
    let path = path.to_string();
    thread::spawn(move || {
        if conn.is_p2p() || conn.name_available(&destination).unwrap_or(false) {
            collect_objects(&conn, &sender, &destination, &path);
            collect_events(&conn, &sender, &destination, &path);
        }
        sender.emit(ObjectEvent::Gone);
    });
}

fn collect_objects(
    conn: &DBusConnection,
    sender: &BridgeSender<ObjectEvent>,
    destination: &str,
    path: &str,
) {
    let proxy = match manager_proxy(conn, destination, path) {
        Ok(proxy) => proxy,
        Err(_) => return,
    };
    match proxy.call::<_, _, ManagedObjects>("GetManagedObjects", &()) {
        Ok(objects) => sender.emit(ObjectEvent::Sync(objects)),
        Err(error) => tracing::warn!(target: "riode::toolkit", "get_managed_objects: {error}"),
    }
}

fn collect_events(
    conn: &DBusConnection,
    sender: &BridgeSender<ObjectEvent>,
    destination: &str,
    path: &str,
) {
    let proxy = match manager_proxy(conn, destination, path) {
        Ok(proxy) => proxy,
        Err(_) => return,
    };
    for signal_name in ["InterfacesAdded", "InterfacesRemoved"] {
        if forward_signal(&proxy, sender, signal_name).is_err() {
            return;
        }
    }
    // The BlueZ gotcha (quickshell handles it in their shared properties
    // plumbing): property updates ride `org.freedesktop.DBus.Properties` on
    // each object's own path, not the object-manager signals. One match rule
    // over the tree's namespace picks them all up; changed properties merge
    // exactly like an `InterfacesAdded` of the same shape.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(destination)
        .expect("valid sender")
        .interface("org.freedesktop.DBus.Properties")
        .expect("valid interface")
        .member("PropertiesChanged")
        .expect("valid member")
        .path_namespace(path)
        .expect("valid path")
        .build();
    let Ok(stream) = zbus::blocking::MessageIterator::for_match_rule(rule, conn.raw(), None) else {
        return;
    };
    for message in stream {
        let Ok(message) = message else { continue };
        if let Some(event) = parse_properties_changed(&message) {
            sender.emit(event);
        }
    }
}

fn parse_properties_changed(message: &zbus::message::Message) -> Option<ObjectEvent> {
    let (interface, changed, _invalidated): (String, HashMap<String, OwnedValue>, Vec<String>) =
        message.body().deserialize().ok()?;
    let path = message.header().path()?.to_string();
    (!changed.is_empty()).then(|| {
        ObjectEvent::Added(
            OwnedObjectPath::try_from(path).expect("valid path"),
            HashMap::from([(interface, changed)]),
        )
    })
}

fn forward_signal(
    proxy: &zbus::blocking::Proxy<'_>,
    sender: &BridgeSender<ObjectEvent>,
    signal_name: &str,
) -> Result<(), ()> {
    let stream = proxy.receive_signal(signal_name).map_err(|_| ())?;
    for message in stream {
        if let Some(event) = parse_object_event(signal_name, &message) {
            sender.emit(event);
        }
    }
    Err(()) // the stream ended: the daemon is gone
}

fn parse_object_event(signal_name: &str, message: &zbus::message::Message) -> Option<ObjectEvent> {
    let body = message.body();
    match signal_name {
        "InterfacesAdded" => {
            let (path, interfaces): (OwnedObjectPath, _) = body.deserialize().ok()?;
            Some(ObjectEvent::Added(path, interfaces))
        }
        "InterfacesRemoved" => {
            let (path, interfaces): (OwnedObjectPath, Vec<String>) = body.deserialize().ok()?;
            Some(ObjectEvent::Removed(path, interfaces))
        }
        _ => None,
    }
}

fn manager_proxy(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
) -> Result<zbus::blocking::Proxy<'static>, riode_toolkit_common::HookError> {
    zbus::blocking::Proxy::new_owned(
        conn.raw().clone(),
        destination.to_string(),
        path.to_string(),
        "org.freedesktop.DBus.ObjectManager".to_string(),
    )
    .map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "object manager proxy: {e}");
        riode_toolkit_common::HookError::Backend(format!("object manager proxy: {e}"))
    })
}
