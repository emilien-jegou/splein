# riode-toolkit-dbus

Generic DBus plumbing for riode toolkit hooks: connections, property groups, object managers

Three pieces, the same ones quickshell's `src/dbus` plumbing provides:

- [`DBusConnection`]: a session/system bus connection owned by a backend
thread; `name_available` answers presence of a service.
- [`use_property_group`]: a DBus object's properties as reactive state —
an initial `GetAll`, then `PropertiesChanged` applied on the reactive
thread. The quickshell pattern (buffer changes until the initial `GetAll`
lands) is built in: nothing is delivered before `ready`.
- [`use_object_manager`]: an `org.freedesktop.DBus.ObjectManager` watch —
the initial `GetManagedObjects` plus `InterfacesAdded`/`InterfacesRemoved`
and the `PropertiesChanged` relay from the tree's namespace (the BlueZ
pattern: property updates ride `org.freedesktop.DBus.Properties`, not the
object-manager signals).

Hooks run their DBus work on backend threads and marshal state through a
[`riode_toolkit_common::Bridge`]; signals resolve on the reactive thread
only. Signal match rules register before the initial sync call, so nothing
in the sync window is lost. Availability follows the quickshell rule:
`available` tracks the service name — a daemon that starts after the hook
is picked up via `NameOwnerChanged`, and changes arriving before the sync
completes are buffered.

A `PropertyGroup` or `ObjectManager` no longer wanted is `dispose()`d:
that stops its collector thread and bus match rule instead of leaking
them for the connection's lifetime.

Part of the riode toolkit family; see the documentation site's Libraries section for usage.
