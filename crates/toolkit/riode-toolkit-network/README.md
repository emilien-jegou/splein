# riode-toolkit-network

NetworkManager as reactive state for riode: connectivity, wifi, wired, saved profiles

- [`use_network`]: manager state (connectivity, wifi switches), device
lists, saved profiles, connect/psk — over the system bus. Absent daemon
→ the inert head.

The whole tree comes through one `ObjectManager` watch (NM publishes its
devices and access points there), so devices are *derived state*, not
hand-tracked objects. Wifi state machines follow quickshell's
`src/network` mapping; connection failure reasons (the full
`ActiveConnection` state walk) are a follow-up — `last_failure` currently
reports immediate call failures only.

Part of the riode toolkit family; see the documentation site's Libraries section for usage.
