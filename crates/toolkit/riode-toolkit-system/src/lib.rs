// Responsibility: Facade of riode-toolkit-system — the use_logind hook.

mod logind;
mod power;
mod session;
mod types;

pub use logind::{Logind, LogindEvent};
pub use power::{power, InhibitRequest, Inhibitor, PowerAction};
pub use session::{LoginSession, MANAGER_INTERFACE, MANAGER_PATH, SESSION_INTERFACE};
pub use types::{InhibitMode, InhibitWhat, SessionState};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Bridge;
use riode_toolkit_dbus::{BusKind, DBusConnection};
use std::cell::RefCell;
use std::rc::Rc;

/// The logind head, live over the system bus. With no logind (containers,
/// sandboxes) the head is inert; events feed through [`Logind::handle`] only.
///
/// The conversation runs on one backend thread: `ListSessions` for the
/// initial session list, then the manager's SessionNew/SessionRemoved/
/// PrepareForSleep/PrepareForShutdown signals.
/// The session, as a shell would drive it:
///
/// ```rust,no_run
/// use riode_toolkit_system::{use_logind, InhibitWhat, InhibitRequest, power, PowerAction};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let logind = use_logind(runtime);
///
/// logind.sleeping().watch(|sleeping| if *sleeping { /* fade the screen */ });
/// // the inhibitor lands on the signal once logind answers, never blocking a frame:
/// let held = logind.inhibit(InhibitRequest::new(InhibitWhat::IDLE_ONLY, "rio-shell", "on battery"));
/// power(PowerAction::Suspend);
/// ```
pub fn use_logind(runtime: Rc<RefCell<ReactiveRuntime>>) -> Logind {
    let logind = Logind::new(Rc::clone(&runtime));
    let conn = DBusConnection::connect(BusKind::System);
    let Ok(conn) = conn else {
        logind.handle(&LogindEvent::Gone);
        return logind;
    };
    // Sessions subscribe through this shared connection; the head never
    // connects inside `handle` (that would block the reactive thread).
    let logind = logind.on_connection(conn.clone());
    let (bridge, sender) = Bridge::channel();
    let apply = {
        let logind = logind.clone();
        move |event: &LogindEvent| logind.handle(event)
    };
    bridge.on_event(apply);
    let lease = riode_toolkit_common::Subscription::new(&runtime, Rc::new(move || bridge.pump()));
    std::thread::Builder::new()
        .name("riode-logind".into())
        .spawn(move || logind::run_backend(sender, &conn))
        .expect("spawn logind backend");
    logind.with_lease(lease)
}
