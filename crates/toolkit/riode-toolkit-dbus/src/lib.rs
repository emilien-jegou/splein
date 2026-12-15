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
//!   the initial `GetManagedObjects` plus `InterfacesAdded`/`InterfacesRemoved`
//!   and the `PropertiesChanged` relay from the tree's namespace (the BlueZ
//!   pattern: property updates ride `org.freedesktop.DBus.Properties`, not the
//!   object-manager signals).
//!
//! Hooks run their DBus work on backend threads and marshal state through a
//! [`riode_toolkit_common::Bridge`]; signals resolve on the reactive thread
//! only. Signal match rules register before the initial sync call, so nothing
//! in the sync window is lost. Availability follows the quickshell rule:
//! `available` tracks the service name — a daemon that starts after the hook
//! is picked up via `NameOwnerChanged`, and changes arriving before the sync
//! completes are buffered.
//!
//! A `PropertyGroup` or `ObjectManager` no longer wanted is `dispose()`d:
//! that stops its collector thread and bus match rule instead of leaking
//! them for the connection's lifetime.

mod cancel;
mod connection;
mod group_set;
mod managed;
mod object_manager;
mod object_collector;
mod property_collector;
mod property_group;
mod target;
mod watch_stream;

pub use connection::{BusKind, DBusConnection};
pub use group_set::GroupSet;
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
pub use property_group::{GroupStop, PropertyEvent, PropertyGroup};
pub use target::{DBusInterface, DBusObject};
pub use watch_stream::{WatchStop, WatchedMessages};
pub use zbus::zvariant::OwnedValue;
