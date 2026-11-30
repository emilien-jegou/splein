// Responsibility: Facade of riode-toolkit-bluetooth — BlueZ device/adapter hooks.

mod bluez;
mod device;
mod types;

/// The bluetooth devices, as a settings panel would read them:
///
/// ```rust,no_run
/// use riode_toolkit_bluetooth::use_bluetooth;
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let bt = use_bluetooth(runtime);
///
/// bt.default_adapter().get();    // Option<BtAdapter>
/// for device in bt.devices().get() {
///     device.name().get();
/// }
/// ```
pub use bluez::{use_bluetooth, Bluetooth, BluezEvent};
pub use device::{BtAdapter, BtDevice};
pub use types::{AdapterState, DeviceState};
