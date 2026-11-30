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

/// A held sleep/shutdown inhibitor. The fd lock lives as long as this
/// handle; drop it (or let the shell tree drop it) to release.
pub struct Inhibitor {
    _fd: zbus::zvariant::OwnedFd,
}

impl Inhibitor {
    /// Takes an inhibitor on the system bus. `None` when logind is absent.
    pub fn take(what: InhibitWhat, who: &str, why: &str, mode: InhibitMode) -> Option<Inhibitor> {
        if what.wire().is_empty() {
            return None;
        }
        let conn = DBusConnection::connect(BusKind::System).ok()?;
        let proxy = zbus::blocking::Proxy::new_owned(
            conn.raw().clone(),
            "org.freedesktop.login1".to_string(),
            MANAGER_PATH.to_string(),
            MANAGER_INTERFACE.to_string(),
        )
        .ok()?;
        let fd: zbus::zvariant::OwnedFd = proxy
            .call(
                "Inhibit",
                &(what.wire(), who.to_string(), why.to_string(), mode.wire()),
            )
            .ok()?;
        Some(Inhibitor { _fd: fd })
    }
}
