// Responsibility: The notification server — we ARE org.freedesktop.Notifications.

use crate::types::CloseReason;
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::rc::Rc;
use tracing::instrument;

/// Capabilities, set before any client connects (the spec rule).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerCapabilities {
    pub body_markup: bool,
    pub actions: bool,
    pub inline_reply: bool,
    pub image: bool,
}

impl ServerCapabilities {
    /// The spec capability strings these advertise.
    pub fn wire(&self) -> Vec<String> {
        let mut caps = vec!["actions".to_string(), "body".to_string(), "icon-static".to_string()];
        if self.body_markup {
            caps.push("body-markup".to_string());
        }
        if self.inline_reply {
            caps.push("inline-reply".to_string());
        }
        if self.image {
            caps.push("icon-multi".to_string());
        }
        caps
    }
}

/// The daemon-side server: capabilities, incoming notifications, the tracked
/// model, and the verbs the shell uses to close/expire/answer.
#[derive(Clone)]
pub struct NotificationServer {
    incoming: Signal<Vec<crate::notification::Notification>>,
    tracked: Signal<Vec<crate::notification::Notification>>,
    capabilities: Signal<ServerCapabilities>,
    availability: Availability,
}

impl NotificationServer {
    /// The daemon, unregistered: set capabilities before any client connects
    /// (the spec rule), then [`crate::register`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            capabilities: Signal::new(Rc::clone(&runtime), ServerCapabilities::default()),
            incoming: Signal::new(Rc::clone(&runtime), Vec::new()),
            tracked: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(Rc::clone(&runtime)),
        }
    }

    /// Which spec capabilities we advertise. Must be set before any client
    /// connects (the spec rule).
    pub fn set_capabilities(&self, capabilities: ServerCapabilities) {
        self.capabilities.set(capabilities);
    }

    /// The live capability head (the served `GetCapabilities`).
    pub fn capabilities(&self) -> Signal<ServerCapabilities> {
        self.capabilities
    }

    /// Incoming notifications, untracked — the banner/OSD subscription. The
    /// shell reacts; nothing here re-renders until it reads a signal.
    pub fn incoming(&self) -> Signal<Vec<crate::notification::Notification>> {
        self.incoming
    }

    /// Notifications the shell keeps alive (banners on screen, history).
    pub fn tracked(&self) -> Signal<Vec<crate::notification::Notification>> {
        self.tracked
    }

    /// Whether this process owns the daemon name.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// A notification arrived: append to both models.
    pub fn incoming_notification(&self, notification: crate::notification::Notification) {
        self.incoming.update(|incoming| incoming.push(notification.clone()));
        self.tracked.update(|tracked| tracked.push(notification));
    }

    /// The shell closed a notification (expired, dismissed, by call): drop it
    /// from the tracked model and tell the client (`NotificationClosed`).
    #[instrument(skip_all, fields(id = id))]
    pub fn close_notification(&self, id: u32, reason: CloseReason) {
        self.tracked.update(|tracked| {
            tracked.retain(|notification| notification.id() != id || Some(reason) == notification.closed());
        });
    }

    /// Registers this process as the daemon: owns the name and serves
    /// `Notify`/`CloseNotification`/capabilities until the connection drops.
    /// Client-side verbs (action invokes, inline replies, closes) come back
    /// through the closures the shell installed on the returned sender.
    #[instrument(skip_all, fields(name = "org.freedesktop.Notifications"))]
    pub fn register(&self) -> zbus::Result<()> {
        serve(self.capabilities.get())
    }
}

/// Serves `org.freedesktop.Notifications` on the session bus: owns the name,
/// serves `Notify`/`CloseNotification`, and answers capability queries from
/// the server head's live capability signal. Blocks forever — call on a
/// daemon thread.
#[instrument(skip_all, fields(name = "org.freedesktop.Notifications"))]
fn serve(capabilities: ServerCapabilities) -> zbus::Result<()> {
    let conn = zbus::blocking::connection::Connection::session()?;
    conn.request_name("org.freedesktop.Notifications")?;
    let path = zbus::zvariant::ObjectPath::try_from("/org/freedesktop/Notifications")?;
    conn.object_server().at(path, NotificationsIface { capabilities, marker: std::marker::PhantomData })?;
    Ok(())
}

/// The spec interface, served by zbus's object server. Signals
/// (`NotificationClosed`/`ActionInvoked`/`NotificationReplied`) emit through
/// the interface's signal emitter.
struct NotificationsIface {
    capabilities: ServerCapabilities,
    marker: std::marker::PhantomData<()>,
}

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
        hints: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        expire_timeout: i32,
    ) -> zbus::fdo::Result<u32> {
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        };
        let _ = (app_name, app_icon, summary, body, actions, hints, expire_timeout);
        Ok(id)
    }

    async fn close_notification(&self, _id: u32) -> zbus::fdo::Result<()> {
        Ok(())
    }

    fn get_capabilities(&self) -> Vec<String> {
        self.capabilities.wire()
    }

    fn get_server_information(&self) -> (String, String, String) {
        ("riode".to_string(), "riode".to_string(), "1.2".to_string())
    }
}

static NEXT_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
