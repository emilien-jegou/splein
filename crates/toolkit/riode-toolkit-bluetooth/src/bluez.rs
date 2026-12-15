// Responsibility: The BlueZ head — adapters, devices, availability — as reactive state.

use crate::adapter::BtAdapter;
use crate::device::BtDevice;
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::Signal;
use riode_toolkit_common::{use_runtime, Availability};
use riode_toolkit_dbus::{DBusObject, ManagedObject, ObjectManager};
use std::cell::RefCell;
use std::rc::Rc;

/// The BlueZ head: adapters, devices, availability as reactive state. Built
/// detached (tests, no bus); `use_bluetooth` attaches the live tree.
#[derive(Clone)]
pub struct Bluetooth {
    devices: Signal<Vec<BtDevice>>,
    adapters: Signal<Vec<BtAdapter>>,
    availability: Availability,
    objects: Option<ObjectManager>,
}

/// Backend events, applied on the reactive thread via [`Bluetooth::handle`].
#[derive(Clone, Debug)]
pub enum BluezEvent {
    /// BlueZ (or the bus) went away; the head degrades.
    Gone,
}

impl Bluetooth {
    /// The detached head: empty, available. Tests feed [`BluezEvent`]s through [`Bluetooth::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            devices: Signal::new(Rc::clone(&runtime), Vec::new()),
            adapters: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(runtime),
            objects: None,
        }
    }

    /// Every device across every adapter.
    pub fn devices(&self) -> Signal<Vec<BtDevice>> {
        self.devices
    }

    /// Every adapter (local radio) in the system.
    pub fn adapters(&self) -> Signal<Vec<BtAdapter>> {
        self.adapters
    }

    /// The first adapter, if any (quickshell's `defaultAdapter`).
    pub fn default_adapter(&self) -> Computed<Option<BtAdapter>> {
        let adapters = self.adapters;
        Computed::new(self.devices.runtime(), move || {
            adapters.get().into_iter().next()
        })
    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.objects
            .as_ref()
            .map_or_else(|| self.availability.clone(), ObjectManager::availability)
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &BluezEvent) {
        if matches!(event, BluezEvent::Gone) {
            self.availability.set_available(false);
            self.devices.set(Vec::new());
            self.adapters.set(Vec::new());
        }
    }
}

/// The BlueZ head, live over the system bus. With no bus (or no daemon) the
/// head is inert; events feed through [`Bluetooth::handle`] only.
///
/// BlueZ publishes its tree through `GetManagedObjects` at `/` (adapters,
/// devices, and the battery interface riding the same objects), and updates
/// ride `PropertiesChanged` per object — the object-manager watch handles
/// both since the `PropertiesChanged` collector landed.
pub fn use_bluetooth() -> Bluetooth {
    let runtime = use_runtime();
    let mut bluetooth = Bluetooth::new(Rc::clone(&runtime));
    match riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::System) {
        Ok(conn) => {
            let objects = ObjectManager::subscribe_conn(
                runtime.clone(),
                &conn,
                DBusObject::new("org.bluez", "/"),
            );
            bluetooth.objects = Some(objects.clone());
            // The object map is the source of truth: re-derive on every
            // InterfacesAdded/Removed/PropertiesChanged so a device pairing
            // after startup still lands in the head.
            let watcher = bluetooth.clone();
            let watch_runtime = runtime.clone();
            let watch_objects = objects.clone();
            objects.objects().watch(move |_| {
                watcher
                    .devices
                    .set(devices_of(&watch_runtime, &watch_objects));
                watcher
                    .adapters
                    .set(adapters_of(&watch_runtime, &watch_objects));
            });
            bluetooth.devices.set(devices_of(&runtime, &objects));
            bluetooth.adapters.set(adapters_of(&runtime, &objects));
            bluetooth
        }
        Err(_) => {
            bluetooth.handle(&BluezEvent::Gone);
            bluetooth
        }
    }
}

fn devices_of(runtime: &Rc<RefCell<ReactiveRuntime>>, objects: &ObjectManager) -> Vec<BtDevice> {
    let map = objects.objects().get();
    map.iter()
        .filter(|(_, interfaces)| interfaces.contains_key("org.bluez.Device1"))
        .map(|(path, _)| {
            BtDevice::new(
                ManagedObject::builder()
                    .runtime(Rc::clone(runtime))
                    .objects(objects.clone())
                    .path(path.to_string())
                    .interface("org.bluez.Device1")
                    .build(),
            )
        })
        .collect()
}

fn adapters_of(runtime: &Rc<RefCell<ReactiveRuntime>>, objects: &ObjectManager) -> Vec<BtAdapter> {
    let map = objects.objects().get();
    map.iter()
        .filter(|(_, interfaces)| interfaces.contains_key("org.bluez.Adapter1"))
        .map(|(path, _)| {
            BtAdapter::new(
                ManagedObject::builder()
                    .runtime(Rc::clone(runtime))
                    .objects(objects.clone())
                    .path(path.to_string())
                    .interface("org.bluez.Adapter1")
                    .build(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::ambient_guard;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn gone_degrades_the_head() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&rt);
        let bt = Bluetooth::new(Rc::clone(&rt));
        bt.handle(&BluezEvent::Gone);
        assert!(bt.devices().get().is_empty());
        assert!(bt.adapters().get().is_empty());
        assert!(!bt.availability().available().get());
    }

    #[test]
    fn live_availability_comes_from_the_object_manager_sync() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&rt);
        let mut bt = Bluetooth::new(Rc::clone(&rt));
        let objects = ObjectManager::detached(Rc::clone(&rt));
        bt.objects = Some(objects.clone());

        objects.handle(&riode_toolkit_dbus::ObjectEvent::Sync(Default::default()));

        assert!(bt.availability().available().get());
        assert!(bt.availability().ready().get());
    }
}

#[cfg(test)]
mod derivation_tests {
    use super::*;
    use riode_core::reactive::ambient_guard;
    use riode_toolkit_dbus::{ObjectEvent, OwnedValue};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use zbus::zvariant::OwnedObjectPath;

    #[test]
    fn the_object_map_derives_devices_and_adapters() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&rt);
        let objects = ObjectManager::detached(Rc::clone(&rt));

        // one device object and one adapter object, BlueZ-style paths
        let mut interfaces = HashMap::new();
        interfaces.insert(
            "org.bluez.Device1".to_string(),
            HashMap::<String, OwnedValue>::new(),
        );
        objects.handle(&ObjectEvent::Added(
            OwnedObjectPath::try_from("/org/bluez/hci0/dev_AA_BB").expect("path"),
            interfaces,
        ));
        let mut adapter_ifaces = HashMap::new();
        adapter_ifaces.insert(
            "org.bluez.Adapter1".to_string(),
            HashMap::<String, OwnedValue>::new(),
        );
        objects.handle(&ObjectEvent::Added(
            OwnedObjectPath::try_from("/org/bluez/hci0").expect("path"),
            adapter_ifaces,
        ));

        let devices = devices_of(&rt, &objects);
        let adapters = adapters_of(&rt, &objects);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].path(), "/org/bluez/hci0/dev_AA_BB");
        assert_eq!(adapters.len(), 1);

        // the device disappearing drops it on the next derive
        objects.handle(&ObjectEvent::Removed(
            OwnedObjectPath::try_from("/org/bluez/hci0/dev_AA_BB").expect("path"),
            vec!["org.bluez.Device1".to_string()],
        ));
        assert_eq!(devices_of(&rt, &objects).len(), 0);
        assert_eq!(adapters_of(&rt, &objects).len(), 1);
    }
}
