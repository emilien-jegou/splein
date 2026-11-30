// Responsibility: A BlueZ device and adapter as typed reactive state over the object tree.

use crate::types::{device_state, AdapterState, DeviceState};
use riode_core::reactive::Computed;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::ManagedObject;
use tracing::instrument;

/// A BlueZ device (remote peripheral) as typed reactive state. Every accessor
/// is a `Computed` over the object tree; misses read as their documented
/// fallback. Device ops (connect/pair/forget) run on one-shot threads — the
/// confirmed state arrives through the property updates.
#[derive(Clone)]
pub struct BtDevice {
    object: ManagedObject,
}

impl BtDevice {
    /// A device handle over one BlueZ object. Not constructed directly; see [`Bluetooth::devices`].
    pub fn new(object: ManagedObject) -> Self {
        Self { object }
    }

    /// The device's DBus path — identity across add/remove.
    pub fn path(&self) -> &str {
        &self.object.path
    }

    /// Human-readable name; empty until the device was discovered.
    pub fn name(&self) -> Computed<String> {
        self.object.computed::<String, String>("Name", |name| name)
    }

    /// Alias falls back to the address when no name was ever read.
    pub fn alias(&self) -> Computed<String> {
        self.object.computed::<String, String>("Alias", |alias| alias)
    }

    /// The value as reactive state: `String`.
    pub fn icon(&self) -> Computed<String> {
        self.object.computed::<String, String>("Icon", |icon| icon)
    }

    /// State, derived like quickshell does: connected beats paired.
    pub fn state(&self) -> Computed<DeviceState> {
        let object = self.object.clone();
        Computed::new(object.runtime(), move || {
            let connected = object.get::<bool>("Connected").unwrap_or(false);
            let paired = object.get::<bool>("Paired").unwrap_or(false);
            device_state(connected, paired)
        })
    }

    /// Battery fraction 0.0..1.0 via `org.bluez.Battery1` on the same object;
    /// `None` while absent (most devices).
    pub fn battery(&self) -> Computed<Option<f32>> {
        self.object
            .computed::<u8, Option<f32>>("Percentage", |level| {
                if level > 0 {
                    Some(f32::from(level) / 100.0)
                } else {
                    None
                }
            })
    }

    /// The value as reactive state: `bool`.
    pub fn connected(&self) -> Computed<bool> {
        self.object.computed("Connected", |connected: bool| connected)
    }

    /// The value as reactive state: `bool`.
    pub fn paired(&self) -> Computed<bool> {
        self.object.computed("Paired", |paired: bool| paired)
    }

    /// The value as reactive state: `bool`.
    pub fn trusted(&self) -> Computed<bool> {
        self.object.computed("Trusted", |trusted: bool| trusted)
    }

    /// The value as reactive state: `bool`.
    pub fn blocked(&self) -> Computed<bool> {
        self.object.computed("Blocked", |blocked: bool| blocked)
    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.object.availability()
    }

    /// The raw object (custom properties, tests).
    pub fn object(&self) -> &ManagedObject {
        &self.object
    }

    /// Connects (BlueZ `Connect`; implies pairing when unpaired).
    #[instrument(skip_all, fields(device = self.object.path))]
    pub fn connect(&self) {
        self.device_call("Connect");
    }

    /// Pairs (BlueZ `Pair`; the agent conversation is a follow-up).
    #[instrument(skip_all, fields(device = self.object.path))]
    pub fn pair(&self) {
        self.device_call("Pair");
    }

    /// Forgets the device (adapter `RemoveDevice`). The device leaves the
    /// tree; the list update arrives through the object events.
    #[instrument(skip_all, fields(device = self.object.path))]
    pub fn forget(&self) {
        let path = self.object.path.clone();
        std::thread::spawn(move || {
            let Ok(adapter) = default_adapter_proxy() else {
            return;
        };
            let Ok(device) = zbus::zvariant::OwnedObjectPath::try_from(path.as_str()) else {
                return;
            };
            if let Err(error) = adapter.call::<&str, _, ()>("RemoveDevice", &(device,)) {
                tracing::warn!(target: "riode::toolkit", "forget: {error}");
            }
        });
    }

    /// Whether this device auto-connects (`Trusted`).
    #[instrument(skip_all, fields(device = self.object.path))]
    pub fn set_trusted(&self, trusted: bool) {
        self.set_device_property("Trusted", trusted);
    }

    /// Blocks the device (it cannot initiate connections).
    #[instrument(skip_all, fields(device = self.object.path))]
    pub fn set_blocked(&self, blocked: bool) {
        self.set_device_property("Blocked", blocked);
    }

    fn device_call(&self, method: &'static str) {
        let path = self.object.path.clone();
        std::thread::spawn(move || {
            with_proxy("org.bluez", &path, "org.bluez.Device1", |proxy| {
                if let Err(error) = proxy.call::<&str, _, ()>(method, &()) {
                    tracing::warn!(target: "riode::toolkit", "{method}: {error}");
                }
            });
        });
    }

    fn set_device_property(&self, name: &'static str, value: bool) {
        let path = self.object.path.clone();
        std::thread::spawn(move || {
            with_proxy("org.bluez", &path, "org.freedesktop.DBus.Properties", |proxy| {
                let call: zbus::Result<()> =
                    proxy.call("Set", &("org.bluez.Device1", name, zbus::zvariant::Value::from(value)));
                if let Err(error) = call {
                    tracing::warn!(target: "riode::toolkit", "set {name}: {error}");
                }
            });
        });
    }
}

/// An adapter (a local bluetooth radio).
#[derive(Clone)]
pub struct BtAdapter {
    object: ManagedObject,
}

impl BtAdapter {
    /// An adapter handle over one BlueZ object. Not constructed directly; see [`Bluetooth::adapters`].
    pub fn new(object: ManagedObject) -> Self {
        Self { object }
    }

    /// The DBus object path of this device.
    pub fn path(&self) -> &str {
        &self.object.path
    }

    /// Human-facing adapter name (`Alias`).
    pub fn name(&self) -> Computed<String> {
        self.object.computed::<String, String>("Alias", |name| name)
    }

    /// Whether the radio is powered (off = discovery and connections no-op).
    pub fn enabled(&self) -> Computed<bool> {
        self.object.computed("Powered", |powered: bool| powered)
    }

    /// The value as reactive state: `bool`.
    pub fn discovering(&self) -> Computed<bool> {
        self.object.computed("Discovering", |value: bool| value)
    }

    /// The value as reactive state: `AdapterState`.
    pub fn discovering_state(&self) -> Computed<AdapterState> {
        self.object
            .computed::<bool, AdapterState>("Discovering", AdapterState::from_discovering)
    }

    /// The value as reactive state: `bool`.
    pub fn discoverable(&self) -> Computed<bool> {
        self.object.computed("Discoverable", |value: bool| value)
    }

    /// The value as reactive state: `bool`.
    pub fn pairable(&self) -> Computed<bool> {
        self.object.computed("Pairable", |value: bool| value)
    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.object.availability()
    }

    /// The raw object (custom properties, tests).
    pub fn object(&self) -> &ManagedObject {
        &self.object
    }

    /// Powers the radio. Confirmed state arrives through the property update.
    #[instrument(skip_all, fields(adapter = self.object.path))]
    pub fn set_enabled(&self, enabled: bool) {
        let path = self.object.path.clone();
        std::thread::spawn(move || {
            with_proxy("org.bluez", &path, "org.freedesktop.DBus.Properties", |proxy| {
                let call: zbus::Result<()> = proxy.call(
                    "Set",
                    &("org.bluez.Adapter1", "Powered", zbus::zvariant::Value::from(enabled)),
                );
                if let Err(error) = call {
                    tracing::warn!(target: "riode::toolkit", "power: {error}");
                }
            });
        });
    }

    /// Starts/stops discovery. Fire-and-forget; `discovering()` follows.
    #[instrument(skip_all, fields(adapter = self.object.path))]
    pub fn set_discovering(&self, discovering: bool) {
        let method = if discovering { "StartDiscovery" } else { "StopDiscovery" };
        let path = self.object.path.clone();
        std::thread::spawn(move || {
            with_proxy("org.bluez", &path, "org.bluez.Adapter1", |proxy| {
                if let Err(error) = proxy.call::<&str, _, ()>(method, &()) {
                    tracing::warn!(target: "riode::toolkit", "discovery: {error}");
                }
            });
        });
    }
}

fn with_proxy(
    destination: &'static str,
    path: &str,
    interface: &'static str,
    job: impl FnOnce(&zbus::blocking::Proxy),
) {
    let Ok(conn) = zbus::blocking::connection::Connection::system() else {
        tracing::warn!(target: "riode::toolkit", "{destination}: no system bus");
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(&conn, destination, path.to_string(), interface) else {
        tracing::warn!(target: "riode::toolkit", "{destination}: no proxy at {path}");
        return;
    };
    job(&proxy);
}

fn default_adapter_proxy() -> zbus::Result<zbus::blocking::Proxy<'static>> {
    // The blocking proxy holds its own handle to the connection (an Arc
    // internally), so the 'static lifetime is fine once moved in.
    let conn = zbus::blocking::connection::Connection::system()?;
    let path = zbus::zvariant::ObjectPath::try_from("/org/bluez/hci0")?;
    let proxy = zbus::blocking::Proxy::new(&conn, "org.bluez", path, "org.bluez.Adapter1")?;
    Ok(proxy)
}
