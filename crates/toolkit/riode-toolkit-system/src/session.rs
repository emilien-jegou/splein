// Responsibility: One logind session as typed reactive state, plus its verbs.

use crate::types::SessionState;
use riode_core::reactive::{Computed, ReactiveRuntime};
use riode_toolkit_dbus::{BusKind, DBusConnection, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;

/// The logind interface names.
pub const MANAGER_PATH: &str = "/org/freedesktop/login1";
/// The logind manager interface, for direct property access.
pub const MANAGER_INTERFACE: &str = "org.freedesktop.login1.Manager";
/// The logind session interface, for direct property access.
pub const SESSION_INTERFACE: &str = "org.freedesktop.login1.Session";

/// One session: its properties as reactive state over its own
/// `org.freedesktop.login1.Session` object.
#[derive(Clone)]
pub struct LoginSession {
    runtime: Rc<RefCell<ReactiveRuntime>>,
    group: PropertyGroup,
    id: String,
    path: String,
}

impl LoginSession {
    /// The typed view over an already-subscribed group (tests feed events).
    pub fn new(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        group: PropertyGroup,
        id: String,
        path: String,
    ) -> Self {
        Self {
            runtime,
            group,
            id,
            path,
        }
    }

    /// Subscribes to a session object over an existing connection.
    pub fn subscribe(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        conn: &DBusConnection,
        id: String,
        path: &str,
    ) -> LoginSession {
        let group = PropertyGroup::subscribe_conn(
            Rc::clone(&runtime),
            conn,
            "org.freedesktop.login1",
            path,
            SESSION_INTERFACE,
        );
        Self::new(runtime, group, id, path.to_string())
    }

    /// The session's bus object path.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The session id ("2", "auto-…").
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The live property head (tests feed [`PropertyEvent`]s here).
    pub fn group(&self) -> &PropertyGroup {
        &self.group
    }

    /// Whether the session is the active one.
    pub fn active(&self) -> Computed<bool> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group.get::<bool>("Active").unwrap_or(false)
        })
    }

    /// The session's state (active/online/closing).
    pub fn state(&self) -> Computed<SessionState> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group
                .get::<String>("State")
                .map(|wire| SessionState::from_wire(&wire))
                .unwrap_or_default()
        })
    }

    /// The session's locked hint (what logind last set via SetLocked).
    pub fn locked(&self) -> Computed<bool> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group.get::<bool>("LockedHint").unwrap_or(false)
        })
    }

    /// Asks logind to signal the lock screen (fires `Lock` on the session —
    /// the shell's lock event).
    pub fn lock(&self) {
        self.call("Lock");
    }

    /// The inverse of [`LoginSession::lock`].
    pub fn unlock(&self) {
        self.call("Unlock");
    }

    /// Updates the locked hint so other listeners see the state.
    pub fn set_locked(&self, locked: bool) {
        let path = self.path.clone();
        std::thread::spawn(move || {
            // The connect itself is blocking system-bus I/O: it belongs on
            // the backend thread, never on the caller (reactive thread).
            let Ok(conn) = DBusConnection::connect(BusKind::System) else { return };
            let Ok(proxy) = zbus::blocking::Proxy::new_owned(
                conn.raw().clone(),
                "org.freedesktop.login1".to_string(),
                path,
                SESSION_INTERFACE.to_string(),
            ) else {
                return;
            };
            if let Err(error) = proxy.call_noreply("SetLocked", &(locked,)) {
                tracing::warn!(target: "riode::toolkit", "set_locked: {error}");
            }
        });
    }

    /// One-shot verb on a backend thread; fire-and-forget by design.
    fn call(&self, method: &str) {
        let path = self.path.clone();
        let method = method.to_string();
        std::thread::spawn(move || {
            // The connect is blocking system-bus I/O: backend thread only.
            let Ok(conn) = DBusConnection::connect(BusKind::System) else { return };
            let Ok(proxy) = zbus::blocking::Proxy::new_owned(
                conn.raw().clone(),
                "org.freedesktop.login1".to_string(),
                path,
                SESSION_INTERFACE.to_string(),
            ) else {
                return;
            };
            if let Err(error) = proxy.call_noreply(method.as_str(), &()) {
                tracing::warn!(target: "riode::toolkit", "{method}: {error}");
            }
        });
    }
}
