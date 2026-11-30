// Responsibility: One notification as reactive state — a one-shot snapshot.

use crate::types::{CloseReason, NotificationAction, Urgency};
use std::collections::HashMap;
use std::time::Duration;

/// One notification as reactive state — a one-shot snapshot taken when the
/// client's `Notify` call landed. Close/invoke/reply verbs live on the
/// server head (they must tell the *client*, which the snapshot cannot).
#[derive(Clone)]
pub struct Notification {
    id: u32,
    app_name: String,
    app_icon: String,
    summary: String,
    body: String,
    urgency: Urgency,
    actions: Vec<NotificationAction>,
    hints: HashMap<String, zbus::zvariant::OwnedValue>,
    expire_timeout: Option<Duration>,
    transient: bool,
    desktop_entry: Option<String>,
    /// Set on close; the server removes tracked instances with it.
    closed: Option<CloseReason>,
}

impl NotificationAction {
    pub(crate) fn pairs(wire: &[String]) -> Vec<NotificationAction> {
        wire.chunks(2)
            .filter(|pair| pair.len() == 2)
            .map(|pair| NotificationAction {
                id: pair[0].clone(),
                label: pair[1].clone(),
            })
            .collect()
    }
}

impl Notification {
    /// Builds the reactive notification from a `Notify` call snapshot.
    #[allow(clippy::too_many_arguments)] // mirrors the spec's wire fields 1:1
    pub fn new(
        id: u32,
        app_name: String,
        app_icon: String,
        summary: String,
        body: String,
        urgency: Urgency,
        actions: Vec<NotificationAction>,
        hints: HashMap<String, zbus::zvariant::OwnedValue>,
        expire_timeout: Option<Duration>,
        transient: bool,
        desktop_entry: Option<String>,
    ) -> Self {
        Self {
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
            closed: None,
        }
    }

    /// The server-assigned id — identity across `replacesId` semantics.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The sending application's name.
    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    /// The app icon name; empty when the client gave none.
    pub fn app_icon(&self) -> &str {
        &self.app_icon
    }

    /// The one-line summary.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// The body text (markup per the negotiated capabilities).
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The urgency level.
    pub fn urgency(&self) -> Urgency {
        self.urgency
    }

    /// `(id, label)` action pairs; invoke via [`Notification::invoke`].
    pub fn actions(&self) -> &[NotificationAction] {
        &self.actions
    }

    /// Raw hints (custom keys, `desktop-entry` for icons, …).
    pub fn hints(&self) -> &HashMap<String, zbus::zvariant::OwnedValue> {
        &self.hints
    }

    /// The expire timeout; `None` means "never expire" (-1 wire).
    pub fn expire_timeout(&self) -> Option<Duration> {
        self.expire_timeout
    }

    /// Whether the notification should skip persistence.
    pub fn transient(&self) -> bool {
        self.transient
    }

    /// The desktop entry for icon lookups, from the hints.
    pub fn desktop_entry(&self) -> Option<&str> {
        self.desktop_entry.as_deref()
    }

    /// Whether this notification was closed already.
    pub fn closed(&self) -> Option<CloseReason> {
        self.closed
    }

    /// Marks it expired (timeout ran out).
    pub fn expire(&mut self) {
        self.closed = Some(CloseReason::Expired);
    }

    /// Marks it dismissed (the user closed it).
    pub fn dismiss(&mut self) {
        self.closed = Some(CloseReason::Dismissed);
    }

}
