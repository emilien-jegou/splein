# riode-toolkit-power

Power toolkit hooks for riode: UPower batteries, power profiles

- [`use_power`]: the UPower head — aggregate display device, every device,
`on_battery` — over the system bus. Absent daemon → the inert head.
- [`use_power_profiles`] (feature `power-profiles`): power-profiles-daemon.

All DBus work runs on backend threads and marshals state through a
[`riode_toolkit_common::Bridge`]; signals resolve on the reactive thread
only. Availability follows the quickshell rule: the daemon's absence is a
degraded head, never a panic or a hang.

Part of the riode toolkit family; see the documentation site's Libraries section for usage.
