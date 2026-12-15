// Responsibility: An org.freedesktop.DBus.ObjectManager watch as reactive state.
//
// The UPower/BlueZ pattern: one initial `GetManagedObjects`, then
// `InterfacesAdded`/`InterfacesRemoved` applied on the reactive thread through
// a [`Bridge`]. DBus work runs on a backend thread; the objects resolve on the
// reactive thread only.

use crate::cancel::Cancel;
use crate::connection::{BusKind, DBusConnection};
use crate::object_collector::spawn_collector;
use crate::target::DBusObject;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge, Subscription};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// One ObjectManager watch: managed objects as reactive state.
#[derive(Clone)]
pub struct ObjectManager {
    objects: Signal<ManagedObjects>,
    availability: Availability,
    /// Shared with the collector thread; `dispose()` flips it.
    cancel: Cancel,
    /// The registration, leased, held for its `Drop`: it ends when the last
    /// clone of this watch goes, not when one of them disposes.
    _lease: Option<Subscription>,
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
    /// One object's invalidated properties whose re-read did not return a value.
    Invalidated(OwnedObjectPath, String, Vec<String>),
    /// The daemon went away; the hook degrades to unavailable.
    Gone,
}

impl ObjectManager {
    /// Subscribes to one DBus ObjectManager tree on the given bus.
    pub fn subscribe(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        kind: BusKind,
        target: DBusObject<'_>,
    ) -> Self {
        match DBusConnection::connect(kind) {
            Ok(conn) => Self::subscribe_conn(runtime, &conn, target),
            Err(_) => {
                // The bus itself is absent: the degraded head, no backend thread.
                let head = Self {
                    objects: Signal::new(Rc::clone(&runtime), ManagedObjects::new()),
                    availability: Availability::degraded(runtime),
                    cancel: Cancel::default(),
                    _lease: None,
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
        target: DBusObject<'_>,
    ) -> Self {
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let objects = Signal::new(Rc::clone(&runtime), ManagedObjects::new());
        let apply = Rc::new(apply_events(objects, availability.clone()));
        bridge.on_event(move |event| apply(event));
        // Keep the bridge drainable by the host's pump_all: without a
        // registration the receiver dies with this scope and every later event is
        // dropped. The lease owns it, so ending it is a drop rather than a call
        // somebody has to remember.
        let lease = Some(Subscription::new(&runtime, Rc::new(move || bridge.pump())));
        let cancel = Cancel::default();
        spawn_collector(
            sender,
            conn.clone(),
            target.destination,
            target.path,
            cancel.clone(),
        );
        Self {
            objects,
            availability,
            cancel,
            _lease: lease,
        }
    }

    /// Stops the watch's collector (its thread and bus match rule) and
    /// degrades the head: the tree clears, availability drops. Idempotent;
    /// shared across clones — a daemon that goes away for good stops its
    /// collector instead of leaking both for the connection's lifetime.
    pub fn dispose(&self) {
        self.cancel.cancel();
        self.handle(&ObjectEvent::Gone);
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
            cancel: Cancel::default(),
            _lease: None,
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
            availability.set_ready(true);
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
        ObjectEvent::Invalidated(path, interface, names) => {
            let mut current = objects.get();
            if let Some(properties) = current
                .get_mut(path)
                .and_then(|interfaces| interfaces.get_mut(interface))
            {
                for name in names {
                    properties.remove(name);
                }
                objects.set(current);
            }
        }
        ObjectEvent::Gone => {
            // The daemon is gone; its objects are no longer valid.
            objects.set(ManagedObjects::new());
            availability.set_available(false);
            availability.set_ready(false);
        }
    }
}
