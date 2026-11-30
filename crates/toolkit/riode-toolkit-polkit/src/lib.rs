// Responsibility: Facade of riode-toolkit-polkit — the freedesktop auth agent.

mod agent;
mod flow;
mod types;

pub use agent::authentication_response;
pub use flow::AuthFlow;
pub use types::{AuthRequest, PolkitEvent, PolkitIdentity};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{pump, Availability, Bridge, BridgeSender};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

/// The unique object path this agent serves.
pub const AGENT_PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent/riode";

/// The polkit head: an `AuthFlow` plus `available` (the authority on the
/// system bus). The backend thread serves the agent interface, registers it
/// with the authority and pumps events through a `Bridge`.
pub struct Polkit {
    pub flow: AuthFlow,
    pub available: Availability,
}

/// A fresh polkit agent head. Without the system bus everything degrades
/// gracefully (`available == false`, no conversations).
///
/// ```rust,no_run
/// use riode_toolkit_polkit::use_polkit;
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let polkit = use_polkit(runtime);
///
/// // the dialog surface reacts as the authority starts and cancels requests
/// let flow = &polkit.flow;
/// flow.prompt().watch(|prompt| println!("prompt: {prompt}"));
/// flow.submit("hunter2");            // answer the current PAM prompt
/// flow.is_successful().get();        // true once the authority accepted
/// ```
pub fn use_polkit(runtime: Rc<RefCell<ReactiveRuntime>>) -> Polkit {
    let flow = AuthFlow::new(Rc::clone(&runtime));
    let available = Availability::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::<PolkitEvent>::channel();
    bridge.on_event({
        let flow = flow.clone();
        move |event| flow.handle(event)
    });
    // Keep the bridge alive and register its drain, or the authority's events
    // would queue into a dropped receiver and the flow would never see them.
    pump::register(&runtime, Rc::new(move || bridge.pump()));

    let (tx, rx) = mpsc::channel::<PolkitEvent>();
    let sink: agent::EventSink = Arc::new(Mutex::new(Some(tx.clone())));
    // The flow hands a finished cookie back over the same channel the agent
    // interface feeds, so the backend can report it to the authority.
    flow.on_authority_events(tx.clone());
    let available_pump = available.clone();
    // SAFETY: getuid has no failure mode.
    let subject = format!("unix-user:{}", unsafe { libc::getuid() });
    std::thread::Builder::new()
        .name("riode-polkit-agent".into())
        .spawn(move || run_agent(sink, rx, sender, available_pump, subject))
        .expect("spawn polkit agent thread");

    Polkit { flow, available }
}

/// The backend conversation: serve the interface, register with the authority,
/// forward authority calls onto the bridge. Losing the bus degrades the head.
fn run_agent(
    sink: agent::EventSink,
    rx: mpsc::Receiver<PolkitEvent>,
    sender: BridgeSender<PolkitEvent>,
    available: Availability,
    subject: String,
) {
    let Ok(conn) =
        riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::System)
    else {
        available.set_available(false);
        return;
    };
    available.set_available(true);
    if agent::serve(conn.raw(), AGENT_PATH, sink).is_err() {
        available.set_available(false);
        return;
    }
    if agent::register(conn.raw(), &subject, "C", AGENT_PATH).is_err() {
        tracing::warn!("polkit: RegisterAuthenticationAgent failed");
    }
    for event in rx {
        match &event {
            // PAM accepted: report the cookie to the authority (the response
            // must carry this process's uid — polkit validates the caller).
            PolkitEvent::Authenticated { cookie } => {
                if let Err(error) =
                    authentication_response(
                        conn.raw(),
                        // SAFETY: getuid takes no arguments and cannot fail.
                        unsafe { libc::getuid() },
                        cookie,
                        &subject,
                    )
                {
                    tracing::warn!("polkit: AuthenticationAgentResponse2 failed: {error}");
                }
            }
            _ => sender.emit(event.clone()),
        }
    }
}
