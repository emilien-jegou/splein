// Responsibility: The network head — manager state, device lists, connect, saved profiles.

use crate::nm_calls::{connection_dict, device_for_ap, with_manager};
use crate::settings::SavedProfile;
use crate::types::{Connectivity, FailReason};
use crate::wifi::{WifiDevice, WifiNetwork};
use crate::wired::WiredDevice;
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::Signal;
use riode_toolkit_common::{Availability, BridgeSender};
use riode_toolkit_dbus::ManagedObject;
use riode_toolkit_dbus::{DBusConnection, DBusObject, ObjectManager, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) const NM: &str = "org.freedesktop.NetworkManager";
pub(super) const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";

/// Backend events beyond the manager/objects subscriptions.
#[derive(Clone, Debug)]
pub enum NetworkEvent {
    /// The saved-profile list landed (or changed).
    SavedProfiles(Vec<SavedProfile>),
    /// The last connect attempt failed with this reason.
    Failed(FailReason),
}

/// The network head. Built detached (tests, no bus); attached by [`use_network`].
#[derive(Clone)]
pub struct Network {
    manager: PropertyGroup,
    objects: ObjectManager,
    last_failure: Signal<Option<FailReason>>,
    saved: Signal<Vec<SavedProfile>>,
    settings_connection: Option<DBusConnection>,
    settings_sender: Option<BridgeSender<NetworkEvent>>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Network {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: nothing synced. Chain [`Network::on_connection`] to go live.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            manager: PropertyGroup::detached(Rc::clone(&runtime)),
            objects: ObjectManager::detached(Rc::clone(&runtime)),
            last_failure: Signal::new(Rc::clone(&runtime), None),
            saved: Signal::new(Rc::clone(&runtime), Vec::new()),
            settings_connection: None,
            settings_sender: None,
        }
    }

    /// Subscribes the manager properties and the object tree over `conn`.
    pub fn on_connection(mut self, conn: &DBusConnection) -> Self {
        self.settings_connection = Some(conn.clone());
        let runtime = self.last_failure.runtime();
        self.manager = PropertyGroup::subscribe_conn(
            Rc::clone(&runtime),
            conn,
            DBusObject::new(NM, "/org/freedesktop/NetworkManager").interface(NM),
        );
        self.objects = ObjectManager::subscribe_conn(
            Rc::clone(&runtime),
            conn,
            DBusObject::new(NM, "/org/freedesktop/NetworkManager"),
        );
        self
    }

    /// The manager property group (custom reads, tests).
    pub fn manager(&self) -> &PropertyGroup {
        &self.manager
    }

    /// The managed object tree (custom derivations, tests).
    pub fn objects(&self) -> &ObjectManager {
        &self.objects
    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.manager.availability()
    }

    /// The connectivity verdict (NM checks it; `check_connectivity` forces a
    /// re-check).
    pub fn connectivity(&self) -> Computed<Connectivity> {
        let manager = self.manager.clone();
        Computed::new(self.last_failure.runtime(), move || {
            manager
                .get::<u32>("Connectivity")
                .map(Connectivity::from_wire)
                .unwrap_or_default()
        })
    }

    /// The software wifi switch.
    pub fn wifi_enabled(&self) -> Computed<bool> {
        self.manager_flag("WirelessEnabled")
    }

    /// The rfkill state — the disabled icon's input.
    pub fn wifi_hardware_enabled(&self) -> Computed<bool> {
        self.manager_flag("WirelessHardwareEnabled")
    }

    /// Wifi devices, derived from the object tree.
    pub fn wifi_devices(&self) -> Computed<Vec<WifiDevice>> {
        self.devices_of(WIFI, WifiDevice::new)
    }

    /// Wired devices, derived from the object tree.
    pub fn wired_devices(&self) -> Computed<Vec<WiredDevice>> {
        self.devices_of(WIRED, WiredDevice::new)
    }

    /// The known (saved) Wi-Fi profiles, from the settings service.
    pub fn saved_profiles(&self) -> Signal<Vec<SavedProfile>> {
        self.saved
    }

    /// Why the last connect attempt failed, if one did.
    pub fn last_failure(&self) -> Signal<Option<FailReason>> {
        self.last_failure
    }

    /// Asks the daemon to re-check connectivity; the property change carries
    /// the verdict. Fire-and-forget.
    pub fn check_connectivity(&self) {
        self.manager_call("CheckConnectivity");
    }

    /// Software wifi switch. Fire-and-forget; the confirmed state arrives
    /// through the property change.
    pub fn enable_wifi(&self, enabled: bool) {
        self.manager_set("WirelessEnabled", enabled);
    }

    /// Connects to an open network (or the saved profile for it).
    pub fn connect(&self, network: &WifiNetwork) {
        self.activate(network, None);
    }

    /// Connects to a secured network; the psk travels to NM, never to us.
    pub fn connect_psk(&self, network: &WifiNetwork, psk: &str) {
        self.activate(network, Some(psk.to_string()));
    }

    /// Deletes a saved profile; the refreshed list lands through the bridge.
    pub fn forget(&self, profile: &SavedProfile) {
        match (&self.settings_connection, &self.settings_sender) {
            (Some(conn), Some(sender)) => {
                crate::settings::forget(conn.clone(), profile.path.clone(), sender.clone());
            }
            _ => tracing::warn!(
                target: "riode::toolkit",
                "forget: NetworkManager settings are not connected"
            ),
        }
    }

    pub(crate) fn settings_events(mut self, sender: BridgeSender<NetworkEvent>) -> Self {
        self.settings_sender = Some(sender);
        self
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &NetworkEvent) {
        match event {
            NetworkEvent::SavedProfiles(profiles) => self.saved.set(profiles.clone()),
            NetworkEvent::Failed(reason) => self.last_failure.set(Some(*reason)),
        }
    }

    fn manager_flag(&self, flag: &'static str) -> Computed<bool> {
        let manager = self.manager.clone();
        Computed::new(self.last_failure.runtime(), move || {
            manager.get::<bool>(flag).unwrap_or(false)
        })
    }

    fn manager_set(&self, name: &'static str, value: bool) {
        with_manager(move |proxy| {
            proxy.set_property(name, value).ok();
        });
    }

    fn manager_call(&self, method: &'static str) {
        with_manager(move |proxy| {
            proxy
                .call::<&str, _, zbus::zvariant::OwnedValue>(method, &())
                .ok();
        });
    }

    /// Devices of one interface kind, from the object tree.
    fn devices_of<T: Clone>(
        &self,
        interface: &'static str,
        wrap: impl Fn(ManagedObject) -> T + 'static,
    ) -> Computed<Vec<T>> {
        let objects = self.objects.clone();
        let runtime = self.last_failure.runtime();
        let wrap = Rc::new(wrap);
        Computed::new(Rc::clone(&runtime), move || {
            let map = objects.objects().get();
            map.iter()
                .filter(|(_, interfaces)| interfaces.contains_key(interface))
                .map(|(path, _)| {
                    wrap(
                        ManagedObject::builder()
                            .runtime(Rc::clone(&runtime))
                            .objects(objects.clone())
                            .path(path.to_string())
                            .interface(interface)
                            .build(),
                    )
                })
                .collect()
        })
    }

    /// NM's AddAndActivateConnection: the settings dict is built from the AP's
    /// own security posture; NM holds the secrets, we hold none of them.
    fn activate(&self, network: &WifiNetwork, psk: Option<String>) {
        let ap_path = network.path().to_string();
        let ssid = network.name().get();
        let Some(device_path) = device_for_ap(&self.objects, &ap_path) else {
            tracing::warn!(target: "riode::toolkit", "connect: no wifi device lists AP {ap_path}");
            self.handle(&NetworkEvent::Failed(FailReason::Unknown));
            return;
        };
        let security = network.security().get();
        with_manager(move |proxy| {
            let (Ok(device_path), Ok(ap_path)) = (
                zbus::zvariant::OwnedObjectPath::try_from(device_path.as_str()),
                zbus::zvariant::OwnedObjectPath::try_from(ap_path.as_str()),
            ) else {
                tracing::warn!(target: "riode::toolkit", "connect: invalid device or AP object path");
                return;
            };
            let settings = connection_dict(&security, &ssid, psk.as_deref());
            let result: zbus::Result<zbus::zvariant::OwnedObjectPath> = proxy.call(
                "AddAndActivateConnection",
                &(settings, device_path, ap_path),
            );
            if let Err(error) = &result {
                tracing::warn!(target: "riode::toolkit", "connect: {error}");
            }
            drop(result);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::ambient_guard;
    use riode_toolkit_dbus::ObjectEvent;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    #[test]
    fn missing_wifi_device_is_not_encoded_as_an_empty_path() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let objects = ObjectManager::detached(Rc::clone(&runtime));
        assert_eq!(device_for_ap(&objects, "/ap0"), None);

        let path = OwnedObjectPath::try_from("/dev0".to_string()).expect("device path");
        let ap = OwnedObjectPath::try_from("/ap0".to_string()).expect("AP path");
        let access_points = Value::from(vec![ap]);
        let props = HashMap::from([(
            "AccessPoints".to_string(),
            OwnedValue::try_from(access_points).expect("owned access points"),
        )]);
        let tree = HashMap::from([(path, HashMap::from([(WIFI.to_string(), props)]))]);
        objects.handle(&ObjectEvent::Sync(tree));
        assert_eq!(device_for_ap(&objects, "/ap0").as_deref(), Some("/dev0"));
    }
}
