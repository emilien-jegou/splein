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

/// What one `Notify` call may cost us.
///
/// A local peer is not a trusted one: these are the sizes the daemon *retains*
/// for as long as a notification is tracked, so they are decided at the wire
/// decoder rather than by whoever calls the bus.
const MAX_TEXT_CHARS: usize = 4 * 1024;
/// Action pairs, not strings: the wire carries an id and a label per action.
const MAX_ACTIONS: usize = 32;
/// Hint entries. Each value is a variant we cannot size cheaply here, so what is
/// bounded is how many of them survive.
const MAX_HINTS: usize = 64;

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
    mut app_name: String,
    mut app_icon: String,
    mut summary: String,
    mut body: String,
    mut actions: Vec<String>,
    mut hints: HashMap<String, OwnedValue>,
    expire_timeout: i32,
) -> Notification {
    // The caps land here, once, at the door: an accessor that clipped its own
    // output would be the second source of truth for the same number.
    for text in [&mut app_name, &mut app_icon, &mut summary, &mut body] {
        clamp(text);
    }
    actions.truncate(MAX_ACTIONS * 2);
    for action in &mut actions {
        clamp(action);
    }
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
    // Truncated after the three hints the daemon *acts* on are read, so a peer
    // flooding hints cannot cost us the urgency of its own notification.
    if hints.len() > MAX_HINTS {
        hints = hints.into_iter().take(MAX_HINTS).collect();
    }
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

/// Cuts `text` to [`MAX_TEXT_CHARS`] on a char boundary.
///
/// Chars, not bytes: a byte cut through a multi-byte char is a panic waiting for
/// the first peer that sends an emoji, and a cap that can panic is not a cap.
fn clamp(text: &mut String) {
    if let Some((cut, _)) = text.char_indices().nth(MAX_TEXT_CHARS) {
        text.truncate(cut);
    }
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
    use super::{
        expiration, notification_from_wire, server_information, MAX_ACTIONS, MAX_TEXT_CHARS,
    };

    #[test]
    fn an_oversized_payload_is_truncated() {
        // A local peer sets these sizes, so the cap is a decision about what the
        // daemon retains — applied once, where the wire becomes a value.
        let notification = notification_from_wire(
            1,
            "app".into(),
            String::new(),
            "s".repeat(MAX_TEXT_CHARS * 2),
            "b".repeat(MAX_TEXT_CHARS * 3),
            (0..200).map(|index| format!("action{index}")).collect(),
            std::collections::HashMap::new(),
            -1,
        );
        assert_eq!(notification.summary().chars().count(), MAX_TEXT_CHARS);
        assert_eq!(notification.body().chars().count(), MAX_TEXT_CHARS);
        assert_eq!(notification.actions().len(), MAX_ACTIONS);
    }

    #[test]
    fn a_multibyte_payload_is_cut_on_a_char_boundary() {
        // A byte cut through a multi-byte char is a panic, which is why the cap
        // counts chars.
        let notification = notification_from_wire(
            1,
            "app".into(),
            String::new(),
            "é".repeat(MAX_TEXT_CHARS * 2),
            String::new(),
            Vec::new(),
            std::collections::HashMap::new(),
            -1,
        );
        assert_eq!(notification.summary().chars().count(), MAX_TEXT_CHARS);
    }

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
