// Responsibility: Facade of riode-toolkit-power — UPower and power-profiles hooks.
//!
//! - [`use_power`]: the UPower head — aggregate display device, every device,
//!   `on_battery` — over the system bus. Absent daemon → the inert head.
//! - [`use_power_profiles`] (feature `power-profiles`): power-profiles-daemon.
//!
//! All DBus work runs on backend threads and marshals state through a
//! [`riode_toolkit_common::Bridge`]; signals resolve on the reactive thread
//! only. Availability follows the quickshell rule: the daemon's absence is a
//! degraded head, never a panic or a hang.

mod backend;
mod device;
mod power;
mod types;

pub use device::UpDevice;
pub use power::{Power, PowerEvent};
pub use types::{Degradation, DeviceKind, PowerProfile, PowerState};

#[cfg(feature = "power-profiles")]
mod profiles;
#[cfg(feature = "power-profiles")]
pub use profiles::{use_power_profiles, PowerProfiles};

/// The UPower head, live over the system bus. With no bus (tests, daemons
/// absent) the head is inert: `available` is false and events feed through
/// [`Power::handle`] only.
/// The battery state, as a bar widget would read it:
///
/// ```rust,no_run
/// use riode_toolkit_power::{use_power, use_power_profiles};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let power = use_power(Rc::clone(&runtime));
///
/// power.on_battery().get();
/// let display = power.display_device().get();   // the battery the bar shows
/// let profiles = use_power_profiles(Rc::clone(&runtime));
/// profiles.profile().get();                     // performance / balanced / saver
/// ```
pub fn use_power(runtime: std::rc::Rc<std::cell::RefCell<ReactiveRuntime>>) -> Power {
    let power = Power::new(std::rc::Rc::clone(&runtime));
    match riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::System) {
        Ok(conn) => {
            let power = power.on_connection(conn.clone());
            let (bridge, sender) = riode_toolkit_common::Bridge::channel();
            let apply = {
                let power = power.clone();
                move |event: &PowerEvent| power.handle(event)
            };
            bridge.on_event(apply);
            let lease =
                riode_toolkit_common::Subscription::new(&runtime, std::rc::Rc::new(move || bridge.pump()));
            // The service conversation blocks (calls + signal iterators):
            // never on the reactive thread.
            std::thread::Builder::new()
                .name("riode-upower-backend".into())
                .spawn(move || backend::run(&conn, sender))
                .expect("spawn upower backend");
            power.with_lease(lease)
        }
        Err(_) => {
            power.handle(&PowerEvent::Gone);
            power
        }
    }
}

use riode_core::reactive::ReactiveRuntime;
