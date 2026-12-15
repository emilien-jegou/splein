// Responsibility: BlueZ adapter state and radio/discovery operations.

use crate::device::{run_command, with_proxy};
use crate::types::AdapterState;
use riode_core::reactive::Computed;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::ManagedObject;
use tracing::instrument;

/// A local Bluetooth radio.
#[derive(Clone)]
pub struct BtAdapter {
    object: ManagedObject,
}

impl BtAdapter {
    /// An adapter handle over one BlueZ object. Not constructed directly; see [`Bluetooth::adapters`].
    pub fn new(object: ManagedObject) -> Self {
        Self { object }
    }

    /// The DBus object path of this adapter.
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
            with_proxy(
                "org.bluez",
                &path,
                "org.freedesktop.DBus.Properties",
                |proxy| {
                    let call: zbus::Result<()> = proxy.call(
                        "Set",
                        &(
                            "org.bluez.Adapter1",
                            "Powered",
                            zbus::zvariant::Value::from(enabled),
                        ),
                    );
                    if let Err(error) = call {
                        tracing::warn!(target: "riode::toolkit", "power: {error}");
                    }
                },
            );
        });
    }

    /// Starts/stops discovery. Fire-and-forget; `discovering()` follows.
    #[instrument(skip_all, fields(adapter = self.object.path))]
    pub fn set_discovering(&self, discovering: bool) {
        let method = if discovering {
            "StartDiscovery"
        } else {
            "StopDiscovery"
        };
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
