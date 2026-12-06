// Responsibility: The zbus side of org.freedesktop.Notifications — the wire iface and its glue to the head.

use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use zbus::zvariant::OwnedValue;

use riode_toolkit_common::BridgeSender;

use crate::notification::{Notification, NotificationFields};
use crate::types::{ServerCapabilities, ServerEvent};
use crate::types::{NotificationAction, Urgency};

/// A command the head sends to the daemon thread (emit a spec signal).
#[derive(Debug)]
pub(crate) enum DaemonCommand {
    /// Emit `NotificationClosed(id, reason)` — the shell dismissed or expired it.
    EmitClosed {
        id: u32,
        reason: u32,
    },
}

/// The wire `hints` → typed notification snapshot.
#[allow(clippy::too_many_arguments)] // the wire signature itself has 8 fields
pub(crate) fn notification_from_wire(
    id: u32,
    app_name: String,
    app_icon: String,
    summary: String,
    body: String,
    actions: Vec<String>,
    hints: HashMap<String, OwnedValue>,
    expire_timeout: i32,
) -> Notification {
    let urgency = hints
        .get("urgency")
        .and_then(|value| u8::try_from(value.clone()).ok())
        .map(Urgency::from_wire)
        .unwrap_or_default();
    // Spec: -1 (daemon default) and 0 (never) both mean the shell owns the
    // lifetime; only a positive millisecond count is a deadline.
    let expire_timeout = expiration(expire_timeout);
    let transient = hints
        .get("transient")
        .and_then(|value| bool::try_from(value.clone()).ok())
        .unwrap_or(false);
    let desktop_entry = hints
        .get("desktop-entry")
        .and_then(|value| String::try_from(value.clone()).ok());
    let actions = NotificationAction::pairs(&actions);
    Notification::new(NotificationFields {
        id,
        app_name,
        app_icon,
        summary,
        body,
        urgency,
        actions,
        hints,
        expire_timeout,
        transient,
        desktop_entry,
    })
}

fn expiration(milliseconds: i32) -> Option<std::time::Duration> {
    u64::try_from(milliseconds)
        .ok()
        .filter(|value| *value > 0)
        .map(std::time::Duration::from_millis)
}

pub(crate) struct NotificationsIface {
    /// Live capability snapshot, kept in sync with the head's signal.
    pub(crate) capabilities: Arc<RwLock<ServerCapabilities>>,
    /// Headward events (Notify / daemon-side close).
    pub(crate) sender: BridgeSender<ServerEvent>,
}

static NEXT_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl NotificationsIface {
    #[allow(clippy::too_many_arguments)] // the spec's Notify wire signature
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> zbus::fdo::Result<u32> {
        // A nonzero replaces_id reuses the client's id (spec); a zero one gets
        // a fresh server-assigned id.
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        };
        let notification = notification_from_wire(
            id,
            app_name,
            app_icon,
            summary,
            body,
            actions,
            hints,
            expire_timeout,
        );
        self.sender.emit(ServerEvent::Notify { id, notification });
        Ok(id)
    }

    async fn close_notification(&self, id: u32) -> zbus::fdo::Result<()> {
        // Spec: closing an unknown id is not an error; the daemon answers
        // nothing and, when the id is known, emits NotificationClosed.
        self.sender.emit(ServerEvent::Closed { id });
        Ok(())
    }

    fn get_capabilities(&self) -> Vec<String> {
        // Read per call: `set_capabilities` after registration still applies.
        self.capabilities
            .read()
            .wire()
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        server_information()
    }
}

fn server_information() -> (String, String, String, String) {
    (
        "riode".to_string(),
        "riode".to_string(),
        env!("CARGO_PKG_VERSION").to_string(),
        "1.2".to_string(),
    )
}

/// Emits the spec's `NotificationClosed` signal on the session connection.
pub(crate) fn emit_notification_closed(conn: &zbus::blocking::Connection, id: u32, reason: u32) {
    let message = zbus::Message::signal(
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "NotificationClosed",
    )
    .expect("static signal path")
    .build(&(id, reason))
    .expect("static signal body");
    if let Err(error) = conn.send(&message) {
        tracing::warn!(target: "riode::toolkit", "NotificationClosed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::{expiration, server_information};

    #[test]
    fn server_information_has_all_four_spec_fields() {
        let (name, vendor, version, spec_version) = server_information();
        assert_eq!(name, "riode");
        assert_eq!(vendor, "riode");
        assert!(!version.is_empty());
        assert_eq!(spec_version, "1.2");
    }

    #[test]
    fn zero_and_negative_expiration_mean_no_deadline() {
        assert_eq!(expiration(0), None);
        assert_eq!(expiration(-1), None);
    }

    #[test]
    fn positive_expiration_is_milliseconds() {
        assert_eq!(expiration(1250), Some(std::time::Duration::from_millis(1250)));
    }
}
