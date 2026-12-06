// Responsibility: Facade of riode-toolkit-polkit — the freedesktop auth agent.

mod agent;
mod flow;
mod types;

pub use flow::AuthFlow;
pub use types::{AuthRequest, PolkitEvent, PolkitIdentity};

use agent::authentication_response;
use parking_lot::Mutex;
use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{Subscription, Availability, Bridge, BridgeSender};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::Arc;

/// The unique object path this agent serves.
pub const AGENT_PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent/riode";

/// The polkit head: an `AuthFlow` plus `available` (the authority on the
/// system bus). The backend thread serves the agent interface, registers it
/// with the authority and pumps events through a `Bridge`.
///
/// The answer to the authority is not part of this surface. A cookie is the
/// authority's challenge, and the one producer of the answer that carries it is
/// the flow's own success transition — so no crate can satisfy a challenge with
/// no PAM behind it:
///
/// ```compile_fail
/// // There is no `authentication_response` to call: the door is crate-internal,
/// // and the cookie that would go through it is the flow's own success.
/// let _ = riode_toolkit_polkit::authentication_response;
/// ```
pub struct Polkit {
    flow: AuthFlow,
    pub available: Availability,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<Subscription>,
}

impl Polkit {
    /// The conversation head: what the dialog reads (`request`, `prompt`, `response_required`,
    /// `is_successful`) and what answers it (`submit`, `cancel`).
    ///
    /// A reader, not a field (`roadmap/audit.md` H7): the flow's `handle` is the authority→UI door,
    /// and a public field would put the whole state machine — including the cookie — one method away
    /// from any crate. What a view does with it is read signals and answer prompts.
    pub fn flow(&self) -> &AuthFlow {
        &self.flow
    }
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
/// let flow = polkit.flow();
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
    let (availability_bridge, availability_sender) = Bridge::<bool>::channel();
    availability_bridge.on_event({
        let available = available.clone();
        move |value| available.set_available(*value)
    });
    let lease = Subscription::new(&runtime, Rc::new(move || {
        bridge.pump() + availability_bridge.pump()
    }));

    let (tx, rx) = mpsc::channel::<PolkitEvent>();
    let sink: agent::EventSink = Arc::new(Mutex::new(Some(tx.clone())));
    // The flow hands a finished cookie back over the same channel the agent
    // interface feeds, so the backend can report it to the authority.
    flow.on_authority_events(tx.clone());
    // SAFETY: getuid has no failure mode.
    let subject = format!("unix-user:{}", unsafe { libc::getuid() });
    std::thread::Builder::new()
        .name("riode-polkit-agent".into())
        .spawn(move || run_agent(sink, rx, sender, availability_sender, subject))
        .expect("spawn polkit agent thread");

    Polkit {
        flow,
        available,
        _lease: Some(lease),
    }
}

/// The backend conversation: serve the interface, register with the authority,
/// forward authority calls onto the bridge. Losing the bus degrades the head.
fn run_agent(
    sink: agent::EventSink,
    rx: mpsc::Receiver<PolkitEvent>,
    sender: BridgeSender<PolkitEvent>,
    availability: BridgeSender<bool>,
    subject: String,
) {
    let Ok(conn) =
        riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::System)
    else {
        availability.emit(false);
        return;
    };
    availability.emit(true);
    if agent::serve(conn.raw(), AGENT_PATH, sink).is_err() {
        availability.emit(false);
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

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::ambient_guard;

    #[test]
    fn availability_events_are_applied_on_the_reactive_thread() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let availability = Availability::new(Rc::clone(&runtime));
        let (bridge, sender) = Bridge::<bool>::channel();
        bridge.on_event({
            let availability = availability.clone();
            move |value| availability.set_available(*value)
        });
        std::thread::spawn(move || sender.emit(true))
            .join()
            .expect("backend thread");

        assert!(!availability.available().get());
        bridge.pump();
        assert!(availability.available().get());
    }
}
