// Responsibility: Facade of riode-toolkit-dbus — generic DBus plumbing for toolkit hooks.
//!
//! Three pieces, the same ones quickshell's `src/dbus` plumbing provides:
//!
//! - [`DBusConnection`]: a session/system bus connection owned by a backend
//!   thread; `name_available` answers presence of a service.
//! - [`use_property_group`]: a DBus object's properties as reactive state —
//!   an initial `GetAll`, then `PropertiesChanged` applied on the reactive
//!   thread. The quickshell pattern (buffer changes until the initial `GetAll`
//!   lands) is built in: nothing is delivered before `ready`.
//! - [`use_object_manager`]: an `org.freedesktop.DBus.ObjectManager` watch —
//!   the initial `GetManagedObjects` plus `InterfacesAdded`/`InterfacesRemoved`.
//!
//! Hooks run their DBus work on backend threads and marshal state through a
//! [`riode_toolkit_common::Bridge`]; signals resolve on the reactive thread
//! only. Availability follows the quickshell rule: `available` tracks the
//! service name, changes arriving before `GetAll` completes are buffered.

mod connection;
mod managed;
mod object_manager;
mod property_group;

pub use connection::{BusKind, DBusConnection};
pub use managed::ManagedObject;
pub use object_manager::{ManagedObjects, ObjectEvent, ObjectManager};
// The escape hatch, as a bespoke integration would use it:
//
// ```rust,no_run
// use riode_toolkit_dbus::{BusKind, DBusConnection};
//
// let conn = DBusConnection::connect(BusKind::System).expect("system bus");
// let up = conn.name_available("org.freedesktop.UPower").unwrap_or(false);
// println!("UPower present: {up}");
// ```
pub use property_group::{PropertyEvent, PropertyGroup};
pub use zbus::zvariant::OwnedValue;
