// Responsibility: Facade of riode-toolkit-notifications — the daemon side of org.freedesktop.Notifications.

mod daemon;
mod notification;
mod server;
mod types;

pub use notification::{Notification, NotificationFields};

/// The wire `actions` array (`[id, label, …]`) as pairs. A dangling id is
/// dropped — clients never send an odd count, but never trust it either.
pub fn action_pairs(wire: &[String]) -> Vec<NotificationAction> {
    NotificationAction::pairs(wire)
}
pub use server::NotificationServer;
pub use types::{ServerCapabilities, ServerEvent};
pub use types::{CloseReason, NotificationAction, RawImage, Urgency};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::use_runtime;
use std::cell::RefCell;
use std::rc::Rc;

/// Registers this process as the notification daemon. Capabilities must be
/// set before any client connects (spec rule) — see
/// [`NotificationServer::set_capabilities`].
///
/// The daemon name is held by the toolkit process, not the shell tree: a
/// reload never drops it (quickshell's `keep_on_reload` maps to Riode's
/// reload story by default).
/// The shell as the notification daemon:
///
/// ```rust,no_run
/// use riode_toolkit_notifications::use_notification_server;
///
/// // In a component body: the hook finds the runtime the body runs on.
/// let server = use_notification_server();
///
/// server.tracked().get();        // the live model of visible notifications
/// server.incoming().watch(|batch| {
///     for n in batch {
///         println!("{}: {}", n.summary(), n.body());
///     }
/// });
/// ```
pub fn use_notification_server() -> NotificationServer {
    let runtime = use_runtime();
    NotificationServer::new(runtime)
}
