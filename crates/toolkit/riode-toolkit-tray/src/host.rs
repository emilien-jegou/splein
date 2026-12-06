// Responsibility: The tray head — the set of items, as reactive state over the watcher.

use crate::item::TrayItem;
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::rc::Rc;

/// Watcher events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug)]
pub enum TrayEvent {
    /// `StatusNotifierItemRegistered(s)` — a watcher address.
    Registered(String),
    /// `StatusNotifierItemUnregistered(s)`.
    Unregistered(String),
    /// The watcher's initial `RegisteredStatusNotifierItems` list.
    RegisteredMany(Vec<String>),
    /// The watcher went away; the head degrades and `use_tray` re-registers.
    Gone,
}

/// The tray head: every tray item on the bus, as reactive state. Items are
/// DERIVED state — the watcher's registered list is the source of truth.
#[derive(Clone)]
pub struct Tray {
    items: Signal<Vec<TrayItem>>,
    addresses: Signal<Vec<String>>,
    availability: Availability,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Tray {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: tests (and `use_tray`) feed [`TrayEvent`]s through
    /// [`Tray::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            items: Signal::new(Rc::clone(&runtime), Vec::new()),
            addresses: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(Rc::clone(&runtime)),
            runtime,
        }
    }

    /// Every ready tray item.
    pub fn items(&self) -> Signal<Vec<TrayItem>> {
        self.items
    }

    /// The watcher's registered addresses (includes items still syncing).
    pub fn addresses(&self) -> Signal<Vec<String>> {
        self.addresses
    }

    /// Whether this host is registered with a watcher.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Applies one watcher event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &TrayEvent) {
        match event {
            TrayEvent::Registered(address) => {
                self.availability.set_available(true);
                if self.addresses.get().contains(address) {
                    return; // duplicate registration — the spec's usual noise
                }
                let item = match crate::session_connection() {
                    Some(conn) => {
                        TrayItem::subscribe(Rc::clone(&self.runtime), &conn, address)
                    }
                    None => TrayItem::degraded(Rc::clone(&self.runtime), address.clone()),
                };
                self.addresses.update(|list| list.push(address.clone()));
                self.items.update(|list| list.push(item));
            }
            TrayEvent::Unregistered(address) => {
                self.addresses.update(|list| list.retain(|a| a != address));
                self.items
                    .update(|list| list.retain(|item| item.address() != address));
            }
            TrayEvent::RegisteredMany(addresses) => {
                self.availability.set_available(true);
                self.availability.set_ready(true);
                for address in addresses {
                    self.handle(&TrayEvent::Registered(address.clone()));
                }
            }
            TrayEvent::Gone => {
                self.availability.set_available(false);
                self.availability.set_ready(false);
                self.items.set(Vec::new());
                self.addresses.set(Vec::new());
            }
        }
    }

    /// Bulk-syncs from the watcher's initial `RegisteredStatusNotifierItems`.
    pub fn sync(&self, addresses: &[String]) {
        self.availability.set_available(true);
        self.availability.set_ready(true);
        for address in addresses {
            self.handle(&TrayEvent::Registered(address.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    #[test]
    fn a_registration_adds_an_item_and_deduplicates() {
        let tray = Tray::new(runtime());
        tray.handle(&TrayEvent::Registered("org.kde.StatusNotifierItem-1-1".into()));
        assert_eq!(tray.addresses().get().len(), 1);
        assert_eq!(tray.items().get().len(), 1);
        // duplicate — the spec's usual noise from eager re-registrations
        tray.handle(&TrayEvent::Registered("org.kde.StatusNotifierItem-1-1".into()));
        assert_eq!(tray.items().get().len(), 1);
    }

    #[test]
    fn an_unregistration_drops_the_item() {
        let tray = Tray::new(runtime());
        tray.handle(&TrayEvent::Registered("org.kde.StatusNotifierItem-1-1".into()));
        tray.handle(&TrayEvent::Unregistered("org.kde.StatusNotifierItem-1-1".into()));
        assert!(tray.items().get().is_empty());
        assert!(tray.addresses().get().is_empty());
    }

    #[test]
    fn gone_clears_everything_and_degrades() {
        let tray = Tray::new(runtime());
        tray.handle(&TrayEvent::Registered("org.kde.StatusNotifierItem-1-1".into()));
        tray.handle(&TrayEvent::Gone);
        assert!(tray.items().get().is_empty());
        assert!(!tray.availability().available().get());
        assert!(!tray.availability().ready().get());
    }

    #[test]
    fn unregistering_an_item_disposes_its_group() {
        let tray = Tray::new(runtime());
        tray.handle(&TrayEvent::Registered("org.kde.StatusNotifierItem-1-1".into()));
        // The stop flag, not the item: holding the item would keep it alive.
        let watch = {
            let listed = tray.items().get();
            listed
                .first()
                .expect("the item is listed")
                .group()
                .stop()
        };
        assert!(!watch.is_stopped(), "a listed item is still watched");
        tray.handle(&TrayEvent::Unregistered("org.kde.StatusNotifierItem-1-1".into()));
        assert!(
            watch.is_stopped(),
            "an item the watcher unregistered stops its collector and match rule"
        );
    }

    #[test]
    fn gone_disposes_every_group() {
        let tray = Tray::new(runtime());
        tray.sync(&["a".into(), "b".into()]);
        let watches: Vec<_> = {
            let listed = tray.items().get();
            listed.iter().map(|item| item.group().stop()).collect()
        };
        assert_eq!(watches.len(), 2, "two items, two watches");
        tray.handle(&TrayEvent::Gone);
        assert!(
            watches.iter().all(|watch| watch.is_stopped()),
            "the watcher going away stops every item's watch, not just one"
        );
    }

    #[test]
    fn sync_seeds_the_initial_items() {
        let tray = Tray::new(runtime());
        tray.sync(&["org.kde.StatusNotifierItem-1-1".into(), "nm-applet".into()]);
        assert_eq!(tray.addresses().get().len(), 2);
        assert!(tray.availability().available().get());
        assert!(tray.availability().ready().get());
    }
}
