// Responsibility: The network head — manager state, device lists, connect, saved profiles.

use riode_toolkit_dbus::ManagedObject;
use crate::settings::SavedProfile;
use crate::types::{Connectivity, FailReason, WifiSecurity};
use crate::wired::WiredDevice;
use crate::wifi::{WifiDevice, WifiNetwork};
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::Signal;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::{DBusConnection, ObjectManager, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;

const NM: &str = "org.freedesktop.NetworkManager";
const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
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
    availability: Availability,
}

impl Network {
    /// The detached head: nothing synced. Chain [`Network::on_connection`] to go live.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            manager: PropertyGroup::detached(Rc::clone(&runtime)),
            objects: ObjectManager::detached(Rc::clone(&runtime)),
            last_failure: Signal::new(Rc::clone(&runtime), None),
            saved: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(runtime),
        }
    }

    /// Subscribes the manager properties and the object tree over `conn`.
    pub fn on_connection(mut self, conn: &DBusConnection) -> Self {
        let runtime = self.last_failure.runtime();
        self.manager = PropertyGroup::subscribe_conn(
            Rc::clone(&runtime),
            conn,
            NM,
            "/org/freedesktop/NetworkManager",
            NM,
        );
        self.objects = ObjectManager::subscribe_conn(
            Rc::clone(&runtime),
            conn,
            NM,
            "/org/freedesktop/NetworkManager",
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
        self.availability.clone()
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
        crate::settings::forget(profile.path.clone());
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
                    wrap(ManagedObject::new(
                        Rc::clone(&runtime),
                        objects.clone(),
                        path.to_string(),
                        interface,
                    ))
                })
                .collect()
        })
    }

    /// NM's AddAndActivateConnection: the settings dict is built from the AP's
    /// own security posture; NM holds the secrets, we hold none of them.
    fn activate(&self, network: &WifiNetwork, psk: Option<String>) {
        let ap_path = network.path().to_string();
        let ssid = network.name().get();
        let device_path = device_for_ap(&self.objects, &ap_path);
        let security = network.security().get();
        with_manager(move |proxy| {
            let (Ok(device_path), Ok(ap_path)) = (
                zbus::zvariant::OwnedObjectPath::try_from(device_path.as_str()),
                zbus::zvariant::OwnedObjectPath::try_from(ap_path.as_str()),
            ) else {
                return;
            };
            let settings = connection_dict(&security, &ssid, psk.as_deref());
            let result: zbus::Result<zbus::zvariant::OwnedObjectPath> =
                proxy.call("AddAndActivateConnection", &(settings, device_path, ap_path));
            if let Err(error) = &result {
                tracing::warn!(target: "riode::toolkit", "connect: {error}");
            }
            drop(result);
        });
    }
}

/// The wifi device that lists `ap` among its access points, or "" (the call
/// will fail loudly enough).
fn device_for_ap(objects: &ObjectManager, ap: &str) -> String {
    let map = objects.objects().get();
    for (path, interfaces) in &map {
        let Some(wifi) = interfaces.get(WIFI) else { continue };
        let listed: Option<Vec<String>> =
            wifi.get("AccessPoints").and_then(|value| value.clone().try_into().ok());
        if listed.is_some_and(|paths| paths.iter().any(|p| p == ap)) {
            return path.to_string();
        }
    }
    String::new()
}

fn connection_dict(
    security: &WifiSecurity,
    ssid: &str,
    psk: Option<&str>,
) -> zbus::zvariant::Value<'static> {
    let sv = |entries: Vec<(&str, zbus::zvariant::Value<'static>)>| {
        let s = zvariant_signature("s");
        let v = zvariant_signature("v");
        let mut dict = zbus::zvariant::Dict::new(&s, &v);
        for (key, value) in entries {
            dict.add(key.to_string(), value).ok();
        }
        zbus::zvariant::Value::Dict(dict)
    };
    let bytes = |text: &str| zbus::zvariant::Value::from(text.as_bytes().to_vec());
    let mut security_settings: Vec<(&str, zbus::zvariant::Value<'static>)> = Vec::new();
    match security {
        WifiSecurity::Sae => security_settings.push(("key-mgmt", "sae".into())),
        WifiSecurity::Wpa2Psk | WifiSecurity::WpaPsk => {
            security_settings.push(("key-mgmt", "wpa-psk".into()))
        }
        _ => {}
    }
    if let Some(psk) = psk {
        security_settings.push(("psk", zbus::zvariant::Value::from(psk.to_string())));
    }
    sv(vec![
        ("802-11-wireless", sv(vec![("ssid", bytes(ssid))])),
        ("802-11-wireless-security", sv(security_settings)),
    ])
}

fn zvariant_signature(text: &str) -> zbus::zvariant::Signature {
    zbus::zvariant::Signature::try_from(text).expect("static signature")
}

/// Runs `job` with a fresh manager proxy on its own thread. The connection
/// outlives the proxy inside this scope; each job connects fresh (the blocking
/// connection owns its internal thread, so per-job connections are cheap).
fn with_manager(job: impl FnOnce(&zbus::blocking::Proxy) + Send + 'static) {
    std::thread::spawn(move || {
        let Ok(conn) = zbus::blocking::connection::Connection::system() else {
            tracing::warn!(target: "riode::toolkit", "no system bus");
            return;
        };
        let Ok(proxy) = zbus::blocking::Proxy::new(&conn, NM, "/org/freedesktop/NetworkManager", NM)
        else {
            tracing::warn!(target: "riode::toolkit", "no manager proxy");
            return;
        };
        job(&proxy);
    });
}
