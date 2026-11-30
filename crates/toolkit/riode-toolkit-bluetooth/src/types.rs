// Responsibility: Wire-to-native types for BlueZ devices and adapters.

/// A device's coarse state, derived (BlueZ has no state enum — quickshell
/// derives it from `Connected`/`Paired` too).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceState {
    #[default]
    Unknown,
    Disconnected,
    Connected,
    /// Paired but not connected.
    Paired,
}

/// Device state from the raw flags: connected beats paired.
pub(crate) fn device_state(connected: bool, paired: bool) -> DeviceState {
    if connected {
        DeviceState::Connected
    } else if paired {
        DeviceState::Paired
    } else {
        DeviceState::Disconnected
    }
}

/// An adapter's state, derived the same way (`Discovering` surfaces
/// separately, quickshell exposes it as its own property).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AdapterState {
    #[default]
    Unknown,
    Discovering,
    Idle,
}

impl AdapterState {
    /// Maps the adapter's `Discovering` flag to an adapter state.
    pub fn from_discovering(discovering: bool) -> Self {
        if discovering {
            Self::Discovering
        } else {
            Self::Idle
        }
    }
}
