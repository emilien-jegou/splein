// Responsibility: The notification server head — capabilities, incoming/tracked models, the shell verbs.

use std::rc::Rc;
use std::sync::{Arc, Mutex, RwLock};

use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{Availability, Bridge};
use tracing::instrument;

use crate::daemon::{DaemonCommand, NotificationsIface};

/// Headward events from the wire daemon, applied by [`NotificationServer::apply`].
#[derive(Clone)]
#[allow(clippy::large_enum_variant)] // the notification is the event's payload
pub enum ServerEvent {
    /// A client's `Notify` landed (id already assigned, replace resolved at the head).
    Notify {
        id: u32,
        notification: crate::notification::Notification,
    },
    /// A client asked to close `id`.
    Closed {
        id: u32,
    },
}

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
    /// The bridge from the wire daemon, installed by [`NotificationServer::register`].
    events: std::cell::RefCell<Option<Bridge<ServerEvent>>>,
    /// Shellward commands, consumed by the daemon thread.
    commands: Arc<Mutex<Option<std::sync::mpsc::Sender<DaemonCommand>>>>,
}

impl NotificationServer {
    /// The daemon, unregistered: set capabilities before any client connects
    /// (the spec rule), then [`crate::register`].
    pub fn new(runtime: Rc<std::cell::RefCell<ReactiveRuntime>>) -> Self {
        Self {
            capabilities: Signal::new(Rc::clone(&runtime), ServerCapabilities::default()),
            incoming: Signal::new(Rc::clone(&runtime), Vec::new()),
            tracked: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(Rc::clone(&runtime)),
            events: std::cell::RefCell::new(None),
            commands: Arc::new(Mutex::new(None)),
        }
    }

    /// Which spec capabilities we advertise. Must be set before any client
    /// connects (the spec rule); after registration the change still reaches
    /// later `GetCapabilities` queries.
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

    /// A notification arrived: append to both models, replacing any tracked
    /// notification with the same id (the spec's `replaces_id` semantics).
    pub fn incoming_notification(&self, notification: crate::notification::Notification) {
        self.incoming.update(|incoming| incoming.push(notification.clone()));
        self.tracked
            .update(|tracked| tracked.retain(|n| n.id() != notification.id()));
        self.tracked.update(|tracked| tracked.push(notification));
    }

    /// The shell closed a notification (expired, dismissed): drop it from the
    /// tracked model and tell the client (`NotificationClosed`).
    #[instrument(skip_all, fields(id = id))]
    pub fn close_notification(&self, id: u32, reason: crate::types::CloseReason) {
        self.tracked.update(|tracked| {
            tracked.retain(|notification| notification.id() != id);
        });
        self.emit_closed(id, reason);
    }

    /// Applies one headward event from the wire daemon. Runs on the reactive
    /// thread (the bridge pump).
    pub fn apply(&self, event: &ServerEvent) {
        match event {
            ServerEvent::Notify { notification, .. } => {
                self.incoming_notification(notification.clone())
            }
            ServerEvent::Closed { id } => {
                self.tracked
                    .update(|tracked| tracked.retain(|notification| notification.id() != *id));
                // Spec: the daemon answers CloseNotification by emitting
                // NotificationClosed for that id.
                self.emit_closed(*id, crate::types::CloseReason::ClosedByCall);
            }
        }
    }

    /// Registers this process as the daemon: owns the name and serves
    /// `Notify`/`CloseNotification`/capabilities until the connection drops.
    #[instrument(skip_all, fields(name = "org.freedesktop.Notifications"))]
    pub fn register(&self) -> zbus::Result<()> {
        let conn = zbus::blocking::connection::Connection::session()?;
        conn.request_name("org.freedesktop.Notifications")?;

        // Headward events land through a bridge, pumped by the host like every
        // toolkit backend; the sender goes to the wire iface.
        let (bridge, sender) = Bridge::channel();
        let head = self.clone();
        bridge.on_event(move |event: &ServerEvent| head.apply(event));
        self.events.borrow_mut().replace(bridge);

        // Capabilities stay live: the head's signal is watched on the reactive
        // thread, mirrored into the snapshot the iface reads per call.
        let capabilities = Arc::new(RwLock::new(self.capabilities.get()));
        let watch = Arc::clone(&capabilities);
        self.capabilities.watch(move |value| {
            *watch.write().expect("capabilities lock") = *value;
        });

        let (command_sender, receiver) = std::sync::mpsc::channel();
        *self.commands.lock().expect("commands lock") = Some(command_sender);
        let iface = NotificationsIface { capabilities, sender };
        let path = zbus::zvariant::ObjectPath::try_from("/org/freedesktop/Notifications")?;
        conn.object_server().at(path, iface)?;

        // The daemon thread owns the connection (keeping it alive serves the
        // object server) and drains the head's shellward commands.
        std::thread::Builder::new()
            .name("notifications-daemon".into())
            .spawn(move || {
                for command in receiver.iter() {
                    match command {
                        DaemonCommand::EmitClosed { id, reason } => {
                            crate::daemon::emit_notification_closed(&conn, id, reason)
                        }
                    }
                }
            })
            .map_err(|error| zbus::Error::InputOutput(Arc::new(std::io::Error::other(error.to_string()))))?;
        Ok(())
    }

    /// Sends a shellward close to the daemon thread; a not-yet-registered head
    /// has nowhere to send it, and dropping the event is the degradation.
    fn emit_closed(&self, id: u32, reason: crate::types::CloseReason) {
        let reason = match reason {
            crate::types::CloseReason::Expired => 1u32,
            crate::types::CloseReason::Dismissed => 2,
            crate::types::CloseReason::ClosedByCall => 3,
        };
        if let Some(sender) = self.commands.lock().expect("commands lock").as_ref() {
            sender.send(DaemonCommand::EmitClosed { id, reason }).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notification::Notification;
    use crate::types::CloseReason;
    use riode_core::reactive::hooks::Cx;

    fn with_head<R>(body: impl FnOnce(&NotificationServer) -> R) -> R {
        let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("test", || {
            let server = NotificationServer::new(runtime);
            body(&server)
        })
    }

    fn sample(id: u32) -> Notification {
        Notification::new(
            id,
            "app".into(),
            String::new(),
            "summary".into(),
            String::new(),
            Default::default(),
            Vec::new(),
            Default::default(),
            None,
            false,
            None,
        )
    }

    #[test]
    fn a_wire_notify_lands_in_both_models_and_a_replaced_id_is_dropped() {
        with_head(|server| {
            server.apply(&ServerEvent::Notify { id: 1, notification: sample(1) });
            assert_eq!(server.incoming().get().len(), 1);
            assert_eq!(server.tracked().get().len(), 1);

            // Same id again (the spec's replaces_id path): the old snapshot goes.
            server.apply(&ServerEvent::Notify { id: 1, notification: sample(1) });
            assert_eq!(server.incoming().get().len(), 2);
            assert_eq!(server.tracked().get().len(), 1);
        })
    }

    #[test]
    fn closing_drops_the_notification_and_only_it() {
        with_head(|server| {
            server.apply(&ServerEvent::Notify { id: 1, notification: sample(1) });
            server.apply(&ServerEvent::Notify { id: 2, notification: sample(2) });

            server.close_notification(1, CloseReason::Dismissed);
            let left = server.tracked().get();
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].id(), 2);
        })
    }

    #[test]
    fn capabilities_set_after_registration_are_served() {
        with_head(|server| {
            let served = Arc::new(RwLock::new(server.capabilities.get()));
            let mirror = Arc::clone(&served);
            server.capabilities.watch(move |value| {
                *mirror.write().expect("lock") = *value;
            });

            server.set_capabilities(ServerCapabilities { body_markup: true, ..Default::default() });
            assert!(served
                .read()
                .expect("lock")
                .wire()
                .contains(&"body-markup".to_string()));
        })
    }
}
