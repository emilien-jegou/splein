// Responsibility: Facade of riode-toolkit-bluetooth — BlueZ device/adapter hooks.

mod bluez;
mod adapter;
mod device;
mod types;

/// The bluetooth devices, as a settings panel would read them:
///
/// ```rust,no_run
/// use riode_toolkit_bluetooth::use_bluetooth;
///
/// // In a component body: the hook finds the runtime the body runs on.
/// let bt = use_bluetooth();
///
/// bt.default_adapter().get();    // Option<BtAdapter>
/// for device in bt.devices().get() {
///     device.name().get();
/// }
/// ```
pub use bluez::{use_bluetooth, Bluetooth, BluezEvent};
pub use adapter::BtAdapter;
pub use device::BtDevice;
pub use types::{AdapterState, DeviceState};
