// Responsibility: A wired ethernet device as reactive state.

use riode_toolkit_dbus::ManagedObject;
use crate::types::DeviceState;
use riode_core::reactive::Computed;


/// A wired ethernet device.
#[derive(Clone)]
pub struct WiredDevice {
    object: ManagedObject,
}

impl WiredDevice {
    /// A device handle over one NM object. Not constructed directly; see [`Network::wired_devices`].
    pub fn new(object: ManagedObject) -> Self {
        Self { object }
    }

    /// The DBus object path of this device.
    pub fn path(&self) -> &str {
        &self.object.path
    }

    /// Interface name (`eth0`).
    pub fn name(&self) -> Computed<String> {
        self.object.computed::<String, String>("Interface", |name| name)
    }

    /// The device's connection state.
    pub fn state(&self) -> Computed<DeviceState> {
        self.object.computed::<u32, DeviceState>("State", DeviceState::from_wire)
    }

    /// Cable in and link up.
    pub fn has_link(&self) -> Computed<bool> {
        self.object.computed::<bool, bool>("Carrier", |carrier| carrier)
    }

    /// Negotiated link speed in Mb/s; 0 while the link is down.
    pub fn link_speed(&self) -> Computed<u32> {
        self.object.computed::<u32, u32>("Speed", |speed| speed)
    }
}
