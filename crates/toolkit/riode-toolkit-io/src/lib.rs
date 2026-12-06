// Responsibility: Facade of riode-toolkit-io — processes, files, config, sockets, clocks.
//!
//! Hooks over plain OS facilities, engine-free: every hook runs its blocking
//! IO on a backend thread and marshals state through a
//! [`riode_toolkit_common::Bridge`]. The hook shapes follow
//! `desired-toolkit-api.md` §10.
//!
//! - [`Process`]: child processes (argv, no shell), line parsers, exit events.
//! - [`FileView`]: a small file as reactive text with change watching and
//!   atomic writes (the write is quick and config-sized by contract).
//! - [`JsonConfig`]: a typed JSON config file — reactive reads, atomic
//!   write-back (the `JsonAdapter` pattern from quickshell, typed).
//! - [`Socket`]/[`SocketServer`]: unix stream client/listener.
//! - [`use_wall_clock`]: wall time at a precision, UTC for now (TZ handling
//!   lands with the desktop toolkit).
//!
//! Deferred to a following pass: the typed inter-instance IPC protocol
//! (`use_ipc_target`, roadmap §1.2), stdin streaming into `Process`.

mod clock;
mod config;
mod file_text;
mod file_view;
mod process;
mod socket;

/// Processes, sockets and configs, as shell glue would use them:
///
/// ```rust,no_run
/// use riode_toolkit_io::{JsonConfig, Precision, Process, Socket, use_wall_clock};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let process = Process::spawn(Rc::clone(&runtime), &["notify-send", "hi"]);
/// process.stdout().get();
///
/// let ipc = Socket::connect(Rc::clone(&runtime), "/run/rio/widget.sock");
/// ipc.send("hello");
///
/// let (clock, wall_clock) = use_wall_clock(Rc::clone(&runtime), Precision::Second);
/// clock.get();
/// wall_clock.stop(); // ends the ticker thread when the view unmounts
///
/// let config = JsonConfig::<String>::open(Rc::clone(&runtime), "cfg.json", "default".into());
/// config.value().get();
/// ```
pub use clock::{use_wall_clock, Precision, WallClock, WallTime};
pub use config::JsonConfig;
pub use file_view::FileView;
pub use process::{Process, ProcessExit};
pub use socket::{Socket, SocketServer};
