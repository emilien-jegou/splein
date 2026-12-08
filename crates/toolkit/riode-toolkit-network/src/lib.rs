// Responsibility: Facade of riode-toolkit-network — NetworkManager as reactive state.
//!
//! - [`use_network`]: manager state (connectivity, wifi switches), device
//!   lists, saved profiles, connect/psk — over the system bus. Absent daemon
//!   → the inert head.
//!
//! The whole tree comes through one `ObjectManager` watch (NM publishes its
//! devices and access points there), so devices are *derived state*, not
//! hand-tracked objects. Wifi state machines follow quickshell's
//! `src/network` mapping; connection failure reasons (the full
//! `ActiveConnection` state walk) are a follow-up — `last_failure` currently
//! reports immediate call failures only.

mod net;
mod nm_calls;
mod settings;
mod types;
mod wifi;
mod wired;

pub use net::{Network, NetworkEvent};
pub use settings::SavedProfile;
pub use types::{security_from_flags, Connectivity, DeviceState, FailReason, WifiSecurity};
pub use wifi::{WifiDevice, WifiNetwork};
pub use wired::WiredDevice;

/// The network head, live over the system bus. With no bus (tests, daemons
/// absent) the head is inert: `available` is false and events feed through
/// [`Network::handle`] only.
/// The network, as a wifi picker would drive it:
///
/// ```rust,no_run
/// use riode_toolkit_network::use_network;
///
/// // In a component body: the hook finds the runtime the body runs on.
/// let net = use_network();
///
/// net.wifi_devices().get();      // adapters with their scan lists
/// net.wifi_enabled().get();
/// net.connectivity().get();      // full / portal / limited / none
/// net.last_failure().get();      // the picker's error surface
/// ```
pub fn use_network() -> Network {
    let runtime = use_runtime();
    let network = Network::new(std::rc::Rc::clone(&runtime));
    match riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::System) {
        Ok(conn) => {
            let network = network.on_connection(&conn);
            let (bridge, sender) = riode_toolkit_common::Bridge::channel();
            let network = network.settings_events(sender.clone());
            let apply = {
                let network = network.clone();
                move |event: &NetworkEvent| network.handle(event)
            };
            bridge.on_event(apply);
            // Keep the bridge alive and drainable by the host's pump_all:
            // a dropped receiver would silently discard every event.
            let lease = riode_toolkit_common::Subscription::new(
                &runtime,
                std::rc::Rc::new(move || bridge.pump()),
            );
            // Saved profiles fetch once; they refresh after every forget.
            std::thread::Builder::new()
                .name("riode-nm-settings".into())
                .spawn(move || settings::fetch_saved_profiles(&conn, sender))
                .expect("spawn nm settings fetch");
            network.with_lease(lease)
        }
        Err(_) => {
            network.handle(&NetworkEvent::Failed(FailReason::Unknown));
            network
        }
    }
}

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::use_runtime;

#[cfg(test)]
mod live_tests {
    /// Live test, `#[ignore]`d by default (rule 2: mock-first, live-second):
    /// `cargo test -p riode-toolkit-network -- --ignored` in a devenv shell.
    #[test]
    #[ignore = "needs a real system bus with NetworkManager"]
    fn network_manager_is_on_the_system_bus() {
        let conn = riode_toolkit_dbus::DBusConnection::connect(
            riode_toolkit_dbus::BusKind::System,
        )
        .expect("system bus");
        assert!(
            conn.name_available("org.freedesktop.NetworkManager")
                .expect("ListNames"),
            "NetworkManager not running on this system"
        );
    }
}
