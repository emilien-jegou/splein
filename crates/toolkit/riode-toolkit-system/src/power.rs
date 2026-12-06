// Responsibility: Power verbs and sleep inhibitors — the calls logind takes.

use crate::session::{MANAGER_INTERFACE, MANAGER_PATH};
use crate::types::{InhibitMode, InhibitWhat};
use riode_toolkit_dbus::{BusKind, DBusConnection};
use std::thread;

/// The power actions logind takes on request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    PowerOff,
    Reboot,
    Suspend,
    Hibernate,
    SuspendThenHibernate,
    HybridSleep,
}

impl PowerAction {
    fn method(&self) -> &'static str {
        match self {
            Self::PowerOff => "PowerOff",
            Self::Reboot => "Reboot",
            Self::Suspend => "Suspend",
            Self::Hibernate => "Hibernate",
            Self::SuspendThenHibernate => "SuspendThenHibernate",
            Self::HybridSleep => "HybridSleep",
        }
    }
}

/// Requests a power action (interactive: logind may ask polkit). Fire-and-
/// forget on a backend thread.
pub fn power(action: PowerAction) {
    thread::spawn(move || {
        let Ok(conn) = DBusConnection::connect(BusKind::System) else {
            return;
        };
        let Ok(proxy) = zbus::blocking::Proxy::new_owned(
            conn.raw().clone(),
            "org.freedesktop.login1".to_string(),
            MANAGER_PATH.to_string(),
            MANAGER_INTERFACE.to_string(),
        ) else {
            return;
        };
        if let Err(error) = proxy.call_noreply(action.method(), &(true,)) {
            tracing::warn!(target: "riode::toolkit", "{}: {error}", action.method());
        }
    });
}

/// A sleep-inhibitor request: what to block, who asks, why, and how.
///
/// One value rather than four positional arguments: at a call site
/// `(InhibitWhat::IDLE_ONLY, "rio-shell", "on battery", InhibitMode::Block)` is a
/// convention read off the signature, and the third string is not obviously the
/// reason rather than the program name.
#[derive(Clone, Copy, Debug)]
pub struct InhibitRequest<'a> {
    pub(crate) what: InhibitWhat,
    pub(crate) who: &'a str,
    pub(crate) why: &'a str,
    pub(crate) mode: InhibitMode,
}

impl<'a> InhibitRequest<'a> {
    /// A request that denies `what` for as long as it is held.
    pub fn new(what: InhibitWhat, who: &'a str, why: &'a str) -> Self {
        Self {
            what,
            who,
            why,
            mode: InhibitMode::Block,
        }
    }

    /// Sets the mode: deny the action while held ([`InhibitMode::Block`]), or
    /// allow it but postpone it until release ([`InhibitMode::Delay`]).
    pub fn mode(self, mode: InhibitMode) -> Self {
        Self { mode, ..self }
    }

    /// What this request blocks — nothing at all when every bit is off.
    pub fn what(&self) -> InhibitWhat {
        self.what
    }
}

/// A held sleep/shutdown inhibitor. The fd lock lives as long as any clone of
/// this handle, and the last one to drop releases it — `Clone` is another lease
/// on the same lock, which is what lets a signal carry it.
#[derive(Clone, Debug)]
pub struct Inhibitor {
    /// Held for its `Drop`: closing the fd is what releases the inhibitor.
    _fd: std::sync::Arc<zbus::zvariant::OwnedFd>,
}

impl Inhibitor {
    /// Takes an inhibitor on the system bus, blocking the calling thread until
    /// logind answers.
    ///
    /// The escape hatch for a caller that owns its thread. A view calls
    /// [`Logind::inhibit`](crate::Logind::inhibit), which asks on the executor
    /// and returns a signal instead of blocking the reactive thread for a bus
    /// round trip. `None` means no inhibitor is held — logind is absent, the
    /// fd was refused, or the request blocks nothing.
    pub fn take(request: InhibitRequest<'_>) -> Option<Inhibitor> {
        let what = request.what.wire();
        if what.is_empty() {
            return None;
        }
        let conn = match DBusConnection::connect(BusKind::System) {
            Ok(conn) => conn,
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "inhibit: {error}");
                return None;
            }
        };
        let proxy = match zbus::blocking::Proxy::new_owned(
            conn.raw().clone(),
            "org.freedesktop.login1".to_string(),
            MANAGER_PATH.to_string(),
            MANAGER_INTERFACE.to_string(),
        ) {
            Ok(proxy) => proxy,
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "inhibit: no login1 manager: {error}");
                return None;
            }
        };
        let call: zbus::Result<zbus::zvariant::OwnedFd> = proxy.call(
            "Inhibit",
            &(what, request.who, request.why, request.mode.wire()),
        );
        match call {
            Ok(fd) => Some(Inhibitor {
                _fd: std::sync::Arc::new(fd),
            }),
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "inhibit refused: {error}");
                None
            }
        }
    }
}
