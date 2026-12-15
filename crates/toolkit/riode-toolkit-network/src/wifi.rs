// Responsibility: A wifi access point and a wifi device as reactive state.

use crate::types::{security_from_flags, ssid_from_bytes, DeviceState, WifiSecurity};
use riode_core::reactive::Computed;
use riode_toolkit_dbus::ManagedObject;

const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";

/// One network in the scan list.
#[derive(Clone)]
pub struct WifiNetwork {
    object: ManagedObject,
}

impl WifiNetwork {
    /// A device handle over one NM object. Not constructed directly; see [`Network::wifi_devices`].
    pub fn new(object: ManagedObject) -> Self {
        Self { object }
    }

    /// The AP's object path (identity).
    pub fn path(&self) -> &str {
        &self.object.path
    }

    /// The connection's user-visible name.
    pub fn name(&self) -> Computed<String> {
        self.object
            .computed::<Vec<u8>, String>("Ssid", ssid_from_bytes)
    }

    /// Signal strength, 0.0..1.0 (NM's 0..100 byte normalized).
    pub fn strength(&self) -> Computed<f64> {
        self.object
            .computed::<u8, f64>("Strength", |s| f64::from(s) / 100.0)
    }

    /// The network's security requirements, derived over all three flag
    /// properties so a change to any of them re-evaluates.
    pub fn security(&self) -> Computed<WifiSecurity> {
        let object = self.object.clone();
        Computed::new(object.runtime(), move || {
            let map = object.map().unwrap_or_default();
            let read = |name: &str| {
                map.get(name)
                    .and_then(|value| value.clone().try_into().ok())
                    .unwrap_or(0u32)
            };
            let privacy = map
                .get("Flags")
                .and_then(|value| value.clone().try_into().ok())
                .map(|flags: u32| flags & 0x1 != 0)
                .unwrap_or(false);
            security_from_flags(privacy, read("WpaFlags"), read("RsnFlags"))
        })
    }

    /// Connected right now: some wifi device's active AP is this one.
    pub fn connected(&self) -> Computed<bool> {
        let this = self.object.clone();
        Computed::new(this.runtime(), move || {
            let map = this.tree().objects().get();
            let active = this.path.clone();
            map.iter().any(|(_path, interfaces)| {
                let Some(wifi) = interfaces.get(WIFI) else {
                    return false;
                };
                wifi.get("ActiveAccessPoint")
                    .and_then(|value| value.clone().try_into().ok())
                    .is_some_and(|value: zbus::zvariant::OwnedObjectPath| value.as_str() == active)
            })
        })
    }
}

/// A wifi device (network interface).
#[derive(Clone)]
pub struct WifiDevice {
    object: ManagedObject,
}

impl WifiDevice {
    /// A device handle over one NM object. Not constructed directly; see [`Network::wifi_devices`].
    pub fn new(object: ManagedObject) -> Self {
        Self { object }
    }

    /// The DBus object path of this device.
    pub fn path(&self) -> &str {
        &self.object.path
    }

    /// Interface name (`wlan0`).
    pub fn name(&self) -> Computed<String> {
        self.object
            .computed::<String, String>("Interface", |name| name)
    }

    /// The device's connection state.
    pub fn state(&self) -> Computed<DeviceState> {
        self.object
            .computed::<u32, DeviceState>("State", DeviceState::from_wire)
    }

    /// The scan list, strongest first.
    pub fn networks(&self) -> Computed<Vec<WifiNetwork>> {
        let this = self.object.clone();
        Computed::new(this.runtime(), move || {
            let map = this.tree().objects().get();
            let mut networks: Vec<WifiNetwork> = this
                .map()
                .and_then(|props| props.get("AccessPoints")?.clone().try_into().ok())
                .map(|paths: Vec<zbus::zvariant::OwnedObjectPath>| {
                    paths
                        .into_iter()
                        .filter_map(|path| {
                            map.keys()
                                .any(|object| object.as_str() == path.as_str())
                                .then(|| {
                                    WifiNetwork::new(
                                        ManagedObject::builder()
                                            .runtime(this.runtime())
                                            .objects(this.tree().clone())
                                            .path(path.to_string())
                                            .interface(AP)
                                            .build(),
                                    )
                                })
                        })
                        .collect()
                })
                .unwrap_or_default();
            networks.sort_by(|a, b| b.strength().get().total_cmp(&a.strength().get()));
            networks
        })
    }

    /// Asks NM to scan now (fire-and-forget; the list updates live).
    pub fn scan(&self) {
        let path = self.object.path.clone();
        with_dbus_object(&path, WIFI, move |proxy| {
            proxy
                .call::<&str, _, ()>(
                    "RequestScan",
                    &std::collections::HashMap::<String, zbus::zvariant::Value>::new(),
                )
                .ok();
        });
    }
}

/// Runs `job` with a proxy at `path` on `interface`, on its own thread (a fresh
/// system-bus connection; the connection outlives the proxy inside this scope).
pub(crate) fn with_dbus_object(
    path: &str,
    interface: &'static str,
    job: impl FnOnce(&zbus::blocking::Proxy) + Send + 'static,
) {
    let path = path.to_string();
    std::thread::spawn(move || {
        let Ok(conn) = zbus::blocking::connection::Connection::system() else {
            tracing::warn!(target: "riode::toolkit", "{interface} {path}: no system bus");
            return;
        };
        let Ok(proxy) = zbus::blocking::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            path.clone(),
            interface,
        ) else {
            tracing::warn!(target: "riode::toolkit", "{interface} {path}: no proxy");
            return;
        };
        job(&proxy);
    });
}
