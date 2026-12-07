// Responsibility: The logind head — sessions, power verbs, sleep inhibitors.

use crate::power::{InhibitRequest, Inhibitor};
use crate::session::{LoginSession, MANAGER_INTERFACE, MANAGER_PATH};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{ask, Availability, BridgeSender};
use riode_toolkit_dbus::{DBusConnection, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;
use tracing::instrument;
use zbus::zvariant::OwnedObjectPath;

/// logind backend events, marshalled to the reactive thread.
#[derive(Clone, Debug)]
pub enum LogindEvent {
    /// `SessionNew(s o)` — id and object path.
    SessionNew(String, String),
    /// `SessionRemoved(s o)`.
    SessionRemoved(String, String),
    /// `PrepareForSleep(b)` — true when sleep starts, false on wake.
    PrepareForSleep(bool),
    /// `PrepareForShutdown(b)`.
    PrepareForShutdown(bool),
    /// The initial `ListSessions` reply: (id, path) pairs.
    InitialSessions(Vec<(String, String)>),
    /// The manager went away; the head degrades.
    Gone,
}

/// Whether this event proves logind is answering.
///
/// The rule is deliberately one line and stated once: the head's availability
/// follows *any* live signal, not the snapshot alone. `Gone` is the only event
/// that says the opposite.
fn answers(event: &LogindEvent) -> bool {
    !matches!(event, LogindEvent::Gone)
}

/// The logind head: the session list and the sleep/shutdown lifecycle as
/// reactive state, the power verbs and inhibitors as calls.
#[derive(Clone)]
pub struct Logind {
    sessions: Signal<Vec<LoginSession>>,
    addresses: Signal<Vec<(String, String)>>,
    sleeping: Signal<bool>,
    availability: Availability,
    /// The shared system-bus connection (resolved once, in `use_logind` —
    /// never a blocking connect inside [`Logind::handle`]).
    conn: Option<DBusConnection>,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Logind {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: tests feed [`LogindEvent`]s through [`Logind::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            sessions: Signal::new(Rc::clone(&runtime), Vec::new()),
            addresses: Signal::new(Rc::clone(&runtime), Vec::new()),
            sleeping: Signal::new(Rc::clone(&runtime), false),
            availability: Availability::new(Rc::clone(&runtime)),
            conn: None,
            runtime,
        }
    }

    /// Attaches the shared system-bus connection: new sessions subscribe
    /// live through it instead of degrading to detached groups.
    pub fn on_connection(mut self, conn: DBusConnection) -> Self {
        self.conn = Some(conn);
        self
    }

    /// Every session logind knows about.
    pub fn sessions(&self) -> Signal<Vec<LoginSession>> {
        self.sessions
    }

    /// The `(id, path)` list behind the sessions (includes ones still syncing).
    pub fn addresses(&self) -> Signal<Vec<(String, String)>> {
        self.addresses
    }

    /// True while a `PrepareForSleep(true)` is outstanding (no wake yet).
    pub fn sleeping(&self) -> Signal<bool> {
        self.sleeping
    }

    /// Whether logind is reachable.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Takes a sleep inhibitor without blocking the reactive thread.
    ///
    /// The request is one job on the runtime's executor and the answer lands on
    /// the returned signal from the host's pump, so a logind that takes a second
    /// to answer costs a frame nothing. `None` reads "no inhibitor held" —
    /// pending, refused and unavailable are the same reading, which is the safe
    /// one for a caller deciding whether it may suspend.
    #[instrument(skip_all, fields(what = ?request.what()))]
    pub fn inhibit(&self, request: InhibitRequest<'_>) -> Signal<Option<Inhibitor>> {
        let (what, mode) = (request.what, request.mode);
        let (who, why) = (request.who.to_string(), request.why.to_string());
        ask(&self.runtime, move || {
            Inhibitor::take(InhibitRequest::new(what, &who, &why).mode(mode))
        })
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &LogindEvent) {
        // Availability means "logind is answering", and every event but `Gone`
        // is logind answering. It used to be set from the initial `ListSessions`
        // snapshot alone, so a snapshot that failed left a live session
        // reporting `available == false` for the rest of the boot — and a
        // consumer gating its verbs on that reading silently did nothing.
        if answers(event) {
            self.availability.set_available(true);
        }
        match event {
            LogindEvent::SessionNew(id, path) => {
                if self.addresses.get().iter().any(|(i, _)| i == id) {
                    return;
                }
                // The connection was resolved once at attach time; a blocking
                // connect here would run on the reactive thread.
                let session = match &self.conn {
                    Some(conn) => LoginSession::subscribe(
                        Rc::clone(&self.runtime),
                        conn,
                        id.clone(),
                        path,
                    ),
                    None => LoginSession::new(
                        Rc::clone(&self.runtime),
                        PropertyGroup::detached(Rc::clone(&self.runtime)),
                        id.clone(),
                        path.clone(),
                    ),
                };
                self.addresses
                    .update(|list| list.push((id.clone(), path.clone())));
                self.sessions.update(|list| list.push(session));
            }
            LogindEvent::SessionRemoved(id, _) => {
                self.addresses.update(|list| list.retain(|(i, _)| i != id));
                // Dispose before dropping: the collector would otherwise
                // block on a dead path forever (one thread + one match rule
                // per session). Dispose lands outside the update closure —
                // it emits signals, which re-enter the runtime.
                let gone: Vec<PropertyGroup> = self
                    .sessions
                    .get()
                    .iter()
                    .filter(|session| session.id() == id)
                    .map(|session| session.group().clone())
                    .collect();
                self.sessions
                    .update(|list| list.retain(|session| session.id() != id));
                for group in gone {
                    group.dispose();
                }
            }
            LogindEvent::InitialSessions(pairs) => {
                for (id, path) in pairs {
                    self.handle(&LogindEvent::SessionNew(id.clone(), path.clone()));
                }
            }
            LogindEvent::PrepareForSleep(starting) => self.sleeping.set(*starting),
            LogindEvent::PrepareForShutdown(_) => {}
            LogindEvent::Gone => self.dispose_all(),
        }
    }

    /// logind went away: every session watch stops, the lists clear and both
    /// availability flags drop — one call, because a `Gone` that clears the
    /// lists and leaves the collectors (or `sleeping`) behind reports a state
    /// the tree no longer has.
    pub fn dispose_all(&self) {
        self.availability.lost();
        self.sleeping.set(false);
        let gone: Vec<PropertyGroup> = self
            .sessions
            .get()
            .iter()
            .map(|session| session.group().clone())
            .collect();
        self.sessions.set(Vec::new());
        self.addresses.set(Vec::new());
        for group in gone {
            group.dispose();
        }
    }

    /// Bulk-syncs the initial session list (the `ListSessions` reply:
    /// `a(suso)` — id, path, user name, seat).
    pub fn sync(&self, sessions: &[(String, String)]) {
        for (id, path) in sessions {
            self.handle(&LogindEvent::SessionNew(id.clone(), path.clone()));
        }
    }
}

/// The backend pump: ListSessions, then the manager signals. Blocks forever.
pub(crate) fn run_backend(sender: BridgeSender<LogindEvent>, conn: &DBusConnection) {
    let Ok(proxy) = zbus::blocking::Proxy::new_owned(
        conn.raw().clone(),
        "org.freedesktop.login1".to_string(),
        MANAGER_PATH.to_string(),
        MANAGER_INTERFACE.to_string(),
    ) else {
        sender.emit(LogindEvent::Gone);
        return;
    };
    let sessions: Result<Vec<(String, OwnedObjectPath, String, String)>, _> =
        proxy.call("ListSessions", &());
    match sessions {
        Ok(list) => {
            let pairs: Vec<(String, String)> = list
                .into_iter()
                .map(|(id, path, _user, _seat)| (id, path.to_string()))
                .collect();
            sender.emit(LogindEvent::InitialSessions(pairs));
        }
        Err(error) => tracing::warn!(target: "riode::toolkit", "ListSessions: {error}"),
    }
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.login1")
        .expect("valid sender")
        .path(MANAGER_PATH)
        .expect("valid path")
        .build();
    let Ok(stream) = zbus::blocking::MessageIterator::for_match_rule(rule, conn.raw(), None) else {
        sender.emit(LogindEvent::Gone);
        return;
    };
    for message in stream {
        let Ok(message) = message else { continue };
        let member = message
            .header()
            .member()
            .map(|m| m.to_string())
            .unwrap_or_default();
        emit_member(&message, &member, &sender);
    }
    sender.emit(LogindEvent::Gone);
}

fn emit_member(message: &zbus::message::Message, member: &str, sender: &BridgeSender<LogindEvent>) {
    match member {
        "SessionNew" | "SessionRemoved" => {
            let parsed: Result<(String, OwnedObjectPath), _> = message.body().deserialize();
            if let Ok((id, path)) = parsed {
                let event = if member == "SessionNew" {
                    LogindEvent::SessionNew(id, path.to_string())
                } else {
                    LogindEvent::SessionRemoved(id, path.to_string())
                };
                sender.emit(event);
            }
        }
        "PrepareForSleep" | "PrepareForShutdown" => {
            let parsed: Result<(bool,), _> = message.body().deserialize();
            if let Ok((starting,)) = parsed {
                let event = if member == "PrepareForSleep" {
                    LogindEvent::PrepareForSleep(starting)
                } else {
                    LogindEvent::PrepareForShutdown(starting)
                };
                sender.emit(event);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod availability_tests {
    use super::{answers, LogindEvent};

    /// Every live signal counts as proof, not just the snapshot: a failed
    /// `ListSessions` used to leave a working logind reported as unavailable.
    #[test]
    fn every_event_but_gone_proves_logind_is_answering() {
        let live = [
            LogindEvent::SessionNew("1".into(), "/org/freedesktop/login1/session/1".into()),
            LogindEvent::SessionRemoved("1".into(), "/org/freedesktop/login1/session/1".into()),
            LogindEvent::PrepareForSleep(true),
            LogindEvent::PrepareForSleep(false),
            LogindEvent::PrepareForShutdown(true),
            LogindEvent::InitialSessions(Vec::new()),
        ];
        for event in &live {
            assert!(answers(event), "{event:?} is logind answering");
        }
        assert!(!answers(&LogindEvent::Gone), "Gone is the one that says otherwise");
    }
}
