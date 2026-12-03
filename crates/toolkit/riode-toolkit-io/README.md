# riode-toolkit-io

IO toolkit hooks for riode: processes, file views, JSON config, unix sockets, clocks

Hooks over plain OS facilities, engine-free: every hook runs its blocking
IO on a backend thread and marshals state through a
[`riode_toolkit_common::Bridge`]. The hook shapes follow
`desired-toolkit-api.md` §10.

- [`Process`]: child processes (argv, no shell), line parsers, exit events.
- [`FileView`]: a small file as reactive text with change watching and
atomic writes (the write is quick and config-sized by contract).
- [`JsonConfig`]: a typed JSON config file — reactive reads, atomic
write-back (the `JsonAdapter` pattern from quickshell, typed).
- [`Socket`]/[`SocketServer`]: unix stream client/listener.
- [`use_wall_clock`]: wall time at a precision, UTC for now (TZ handling
lands with the desktop toolkit).

Deferred to a following pass: the typed inter-instance IPC protocol
(`use_ipc_target`, roadmap §1.2), stdin streaming into `Process`.

Part of the riode toolkit family; see the documentation site's Libraries section for usage.
