// Responsibility: A DBus object's properties as reactive state — GetAll then PropertiesChanged.
//
// The quickshell pattern is built in: property changes arriving before the
// initial `GetAll` lands are buffered (nothing is delivered before `ready`),
// so a reader never sees a changed value from a state the sync has not yet
// revealed. DBus work runs on a backend thread and marshals through a
// [`Bridge`]; signals resolve on the reactive thread only.

use crate::cancel::Cancel;
use crate::property_collector::spawn_collector;
use crate::connection::{BusKind, DBusConnection};
use crate::target::DBusInterface;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{Availability, Bridge, Subscription};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use zbus::zvariant::OwnedValue;

/// One property group: a DBus object's properties as reactive state.
#[derive(Clone)]
pub struct PropertyGroup {
    properties: Signal<Option<HashMap<String, OwnedValue>>>,
    availability: Availability,
    pending_changes: Rc<RefCell<HashMap<String, OwnedValue>>>,
    pending_invalidations: Rc<RefCell<HashSet<String>>>,
    /// Shared with the collector thread; `dispose()` flips it.
    cancel: Cancel,
    /// The registration, leased, held for its `Drop`: it ends when the last
    /// clone of this group goes, not when one of them disposes.
    _lease: Option<Subscription>,
}

/// A group's stop flag, readable after the group is gone.
///
/// The reader half of the group's stop: whoever owns the group disposes it, and
/// this is how a caller (or a test) learns that the collector thread and its bus
/// match rule were told to stop. It holds the flag, not the group, so holding
/// one does not keep the watch alive — which is what makes it observable through
/// a group that a computed still captures.
#[derive(Clone)]
pub struct GroupStop(Cancel);

impl GroupStop {
    /// Whether the group this flag belongs to has stopped.
    pub fn is_stopped(&self) -> bool {
        self.0.is_cancelled()
    }
}

/// Backend events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug)]
pub enum PropertyEvent {
    /// The initial `GetAll` landed; `ready` follows.
    Sync(HashMap<String, OwnedValue>),
    /// A `PropertiesChanged` batch, applied over the synced state.
    Changed(HashMap<String, OwnedValue>),
    /// Property values explicitly invalidated when their re-read failed.
    Invalidated(Vec<String>),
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
        target: DBusInterface<'_>,
    ) -> Self {
        match DBusConnection::connect(kind) {
            Ok(conn) => Self::subscribe_conn(runtime, &conn, target),
            Err(_) => {
                // The bus itself is absent: the degraded head, no backend thread.
                let head = Self {
                    properties: Signal::new(Rc::clone(&runtime), None),
                    availability: Availability::degraded(runtime),
                    pending_changes: Rc::new(RefCell::new(HashMap::new())),
                    pending_invalidations: Rc::new(RefCell::new(HashSet::new())),
                    cancel: Cancel::default(),
                    _lease: None,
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
        target: DBusInterface<'_>,
    ) -> Self {
        let (bridge, sender) = Bridge::channel();
        let availability = Availability::new(Rc::clone(&runtime));
        let properties = Signal::new(Rc::clone(&runtime), None);
        let pending_changes = Rc::new(RefCell::new(HashMap::new()));
        let pending_invalidations = Rc::new(RefCell::new(HashSet::new()));
        let apply = Rc::new(apply_events(
            properties,
            availability.clone(),
            Rc::clone(&pending_changes),
            Rc::clone(&pending_invalidations),
        ));
        bridge.on_event(move |event| apply(event));
        // Keep the bridge drainable by the host's pump_all: without a
        // registration the receiver dies with this scope and every later event
        // is dropped. The lease owns it, so ending it is a drop rather than a
        // call somebody has to remember.
        let lease = Some(Subscription::new(&runtime, Rc::new(move || bridge.pump())));
        let cancel = Cancel::default();
        spawn_collector(
            sender,
            conn,
            target.object.destination,
            target.object.path,
            target.interface,
            cancel.clone(),
        );
        Self {
            properties,
            availability,
            pending_changes,
            pending_invalidations,
            cancel,
            _lease: lease,
        }
    }

    /// Stops the group's collector (its thread and bus match rule) and
    /// degrades the head: the property map clears, availability drops.
    /// Idempotent; shared across clones — a device removed from its tree
    /// stops its per-object watch instead of leaking both for the
    /// connection's lifetime.
    ///
    /// Early stop only: dropping the last clone of the group does the same
    /// thing, so this is for a caller that must end the watch while it still
    /// holds the group.
    pub fn dispose(&self) {
        self.stop_watch();
        self.handle(&PropertyEvent::Gone);
    }

    /// Stops the group's collector — its thread and its bus match rule — without
    /// touching a signal.
    ///
    /// `dispose()` is this plus the degraded head. This is the half a `Drop` may
    /// call: a drop can run inside a signal write (a player leaving a listing is
    /// the last value of a `Signal<Vec<_>>`), and writing a signal there panics
    /// on the runtime borrow rather than clearing anything.
    pub fn stop_watch(&self) {
        self.cancel.cancel();
    }

    /// Applies one backend event directly. Public so tests (and callers with
    /// their own collector) can feed events without the built-in thread.
    pub fn handle(&self, event: &PropertyEvent) {
        apply_event(
            self.properties,
            self.availability.clone(),
            &self.pending_changes,
            &self.pending_invalidations,
            event,
        )
    }

    /// An empty group with no backend thread: the caller feeds events through
    /// [`PropertyGroup::handle`] (tests; manual collectors).
    pub fn detached(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            properties: Signal::new(Rc::clone(&runtime), None),
            availability: Availability::new(runtime),
            pending_changes: Rc::new(RefCell::new(HashMap::new())),
            pending_invalidations: Rc::new(RefCell::new(HashSet::new())),
            cancel: Cancel::default(),
            _lease: None,
        }
    }

    /// The group's stop flag: set when the group is disposed.
    pub fn stop(&self) -> GroupStop {
        GroupStop(self.cancel.clone())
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
    pending_changes: Rc<RefCell<HashMap<String, OwnedValue>>>,
    pending_invalidations: Rc<RefCell<HashSet<String>>>,
) -> impl Fn(&PropertyEvent) + 'static {
    move |event| {
        apply_event(
            properties,
            availability.clone(),
            &pending_changes,
            &pending_invalidations,
            event,
        )
    }
}

fn apply_event(
    properties: Signal<Option<HashMap<String, OwnedValue>>>,
    availability: Availability,
    pending_changes: &RefCell<HashMap<String, OwnedValue>>,
    pending_invalidations: &RefCell<HashSet<String>>,
    event: &PropertyEvent,
) {
    match event {
        PropertyEvent::Sync(map) => {
            let mut merged = map.clone();
            merged.extend(pending_changes.borrow_mut().drain());
            for name in pending_invalidations.borrow_mut().drain() {
                merged.remove(&name);
            }
            properties.set(Some(merged));
            availability.set_available(true);
            availability.set_ready(true);
        }
        PropertyEvent::Changed(map) => {
            let mut current = match properties.get() {
                Some(current) => current,
                None => {
                    pending_changes.borrow_mut().extend(map.clone());
                    for name in map.keys() {
                        pending_invalidations.borrow_mut().remove(name);
                    }
                    return;
                }
            };
            for (name, value) in map {
                current.insert(name.clone(), value.clone());
            }
            properties.set(Some(current));
        }
        PropertyEvent::Invalidated(names) => {
            if let Some(mut current) = properties.get() {
                for name in names {
                    current.remove(name);
                }
                properties.set(Some(current));
            } else {
                let mut pending = pending_invalidations.borrow_mut();
                for name in names {
                    pending.insert(name.clone());
                    pending_changes.borrow_mut().remove(name);
                }
            }
        }
        PropertyEvent::Gone => {
            // The daemon is gone; its state is no longer valid. Clear the map
            // so a stale value never survives a reconnection boundary — the
            // next sync repopulates from the daemon's own answer.
            properties.set(None);
            pending_changes.borrow_mut().clear();
            pending_invalidations.borrow_mut().clear();
            availability.set_available(false);
            availability.set_ready(false);
        }
    }
}
