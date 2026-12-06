// Responsibility: A BlueZ device and adapter as typed reactive state over the object tree.

use crate::types::{device_state, AdapterState, DeviceState};
use riode_core::reactive::Computed;
use riode_toolkit_common::{executor_of, Availability, Runtime};
use riode_toolkit_dbus::ManagedObject;
use tracing::instrument;

/// A BlueZ device (remote peripheral) as typed reactive state. Every accessor
/// is a `Computed` over the object tree; misses read as their documented
/// fallback. Device ops (connect/pair/forget) are jobs on the runtime's
/// executor — the confirmed state arrives through the property updates.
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

    /// The icon name for the device class (e.g. `phone`, `audio-headset`).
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
    /// `None` while absent (most devices). The property lives on its own
    /// interface, not `Device1`, so it gets its own handle.
    pub fn battery(&self) -> Computed<Option<f32>> {
        let battery = ManagedObject::new(
            self.object.runtime(),
            self.object.tree().clone(),
            self.object.path.clone(),
            "org.bluez.Battery1",
        );
        battery.computed::<u8, Option<f32>>("Percentage", |level| {
            Some(f32::from(level) / 100.0)
        })
    }

    /// Whether an ACL connection to the device is up.
    pub fn connected(&self) -> Computed<bool> {
        self.object.computed("Connected", |connected: bool| connected)
    }

    /// Whether pairing has been completed (keys exchanged).
    pub fn paired(&self) -> Computed<bool> {
        self.object.computed("Paired", |paired: bool| paired)
    }

    /// Whether the device may connect without user confirmation.
    pub fn trusted(&self) -> Computed<bool> {
        self.object.computed("Trusted", |trusted: bool| trusted)
    }

    /// Whether incoming connections from the device are rejected.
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
        run_command(&self.object.runtime(), move || {
            // BlueZ device paths are always `<adapter>/dev_XX:…`; the owning
            // adapter is the prefix — hardcoding `hci0` breaks multi-adapter
            // machines and renamed radios.
            let Some(adapter_path) = adapter_path_for(&path) else {
                tracing::warn!(target: "riode::toolkit", "forget {path}: no adapter in path");
                return;
            };
            let Ok(device) = zbus::zvariant::OwnedObjectPath::try_from(path.as_str()) else {
                return;
            };
            with_proxy("org.bluez", &adapter_path, "org.bluez.Adapter1", |proxy| {
                if let Err(error) = proxy.call::<&str, _, ()>("RemoveDevice", &(device,)) {
                    tracing::warn!(target: "riode::toolkit", "forget: {error}");
                }
            });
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
        run_command(&self.object.runtime(), move || {
            with_proxy("org.bluez", &path, "org.bluez.Device1", |proxy| {
                if let Err(error) = proxy.call::<&str, _, ()>(method, &()) {
                    tracing::warn!(target: "riode::toolkit", "{method}: {error}");
                }
            });
        });
    }

    fn set_device_property(&self, name: &'static str, value: bool) {
        let path = self.object.path.clone();
        run_command(&self.object.runtime(), move || {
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

    /// Whether the adapter is in a discovery session.
    pub fn discovering(&self) -> Computed<bool> {
        self.object.computed("Discovering", |value: bool| value)
    }

    /// The discovery session state as a coarse enum (idle, scanning, stopping).
    pub fn discovering_state(&self) -> Computed<AdapterState> {
        self.object
            .computed::<bool, AdapterState>("Discovering", AdapterState::from_discovering)
    }

    /// Whether the adapter is visible to other devices while not discovering.
    pub fn discoverable(&self) -> Computed<bool> {
        self.object.computed("Discoverable", |value: bool| value)
    }

    /// Whether the adapter may accept new pairings.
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
        run_command(&self.object.runtime(), move || {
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
        run_command(&self.object.runtime(), move || {
            with_proxy("org.bluez", &path, "org.bluez.Adapter1", |proxy| {
                if let Err(error) = proxy.call::<&str, _, ()>(method, &()) {
                    tracing::warn!(target: "riode::toolkit", "discovery: {error}");
                }
            });
        });
    }
}

/// Submits one BlueZ command to the runtime's executor.
///
/// A command is one job on a shared, bounded queue — not a thread of its own.
/// The bound is the queue's capacity, so a burst is a logged refusal the caller
/// can observe rather than a thread count nobody watches.
fn run_command(runtime: &Runtime, job: impl FnOnce() + Send + 'static) {
    if let Err(error) = executor_of(runtime).submit(job) {
        tracing::warn!(target: "riode::toolkit", "bluez: command refused: {error}");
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

/// The adapter path owning a BlueZ device path (`/org/bluez/hci0/dev_AA_BB`
/// → `/org/bluez/hci0`), or `None` when the path does not name a device.
fn adapter_path_for(device_path: &str) -> Option<String> {
    let index = device_path.find("/dev_")?;
    Some(device_path[..index].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_adapter_path_is_the_device_path_prefix() {
        assert_eq!(
            adapter_path_for("/org/bluez/hci0/dev_AA_BB_CC").as_deref(),
            Some("/org/bluez/hci0")
        );
        assert_eq!(
            adapter_path_for("/org/bluez/hci1/dev_11_22").as_deref(),
            Some("/org/bluez/hci1"),
            "multi-adapter machines must not be pinned to hci0"
        );
        assert_eq!(adapter_path_for("/org/bluez/hci0"), None);
        assert_eq!(
            adapter_path_for("/org/bluez/hci0/dev_XX/inner/dev_YY").as_deref(),
            Some("/org/bluez/hci0")
        );
    }
}
