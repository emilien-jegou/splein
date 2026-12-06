// Responsibility: The notification server head — capabilities, incoming/tracked models, the shell verbs.

use parking_lot::{Mutex, RwLock};
use std::rc::Rc;
use std::sync::Arc;

use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{use_runtime, Availability, Bridge, Feed, ReadLimits, Subscription};
use tracing::instrument;

use crate::daemon::{DaemonCommand, NotificationsIface};
use crate::types::{ServerCapabilities, ServerEvent};

/// What the two models may retain: one window size for both, so the second
/// cannot be forgotten, and it is the same `ReadLimits` every bounded feed in
/// the toolkit runs under.
const SERVER_LIMITS: ReadLimits = ReadLimits {
    max_record: 4 * 1024,
    max_total: 8 * 1024 * 1024,
    max_records: 128,
};

/// The daemon-side server: capabilities, incoming notifications, the tracked
/// model, and the verbs the shell uses to close/expire/answer.
#[derive(Clone)]
pub struct NotificationServer {
    incoming: Signal<Feed<crate::notification::Notification>>,
    tracked: Signal<Feed<crate::notification::Notification>>,
    capabilities: Signal<ServerCapabilities>,
    availability: Availability,
    /// Shellward commands, consumed by the daemon thread.
    commands: Arc<Mutex<Option<std::sync::mpsc::Sender<DaemonCommand>>>>,
    /// The live subscription mirroring `capabilities` into the daemon's snapshot.
    ///
    /// Held rather than dropped: nothing sweeps an out-of-build watch, so the handle
    /// is the only thing that can stop the mirror when the server goes away.
    capability_watch: Rc<std::cell::RefCell<Option<riode_core::reactive::watch::Watch>>>,
    /// The pump registration, leased when [`NotificationServer::register`] runs.
    ///
    /// A `RefCell` because registration happens on `&self` — and a second
    /// `register` replaces the first lease instead of leaking it.
    _lease: Rc<std::cell::RefCell<Option<Subscription>>>,
}

impl NotificationServer {
    /// The daemon, unregistered: set capabilities before any client connects
    /// (the spec rule), then [`crate::register`].
    pub fn new(runtime: Rc<std::cell::RefCell<ReactiveRuntime>>) -> Self {
        Self {
            capabilities: Signal::new(Rc::clone(&runtime), ServerCapabilities::default()),
            incoming: Signal::new(Rc::clone(&runtime), Feed::with_limits(SERVER_LIMITS)),
            tracked: Signal::new(Rc::clone(&runtime), Feed::with_limits(SERVER_LIMITS)),
            availability: Availability::new(Rc::clone(&runtime)),
            commands: Arc::new(Mutex::new(None)),
            capability_watch: Rc::new(std::cell::RefCell::new(None)),
            _lease: Rc::new(std::cell::RefCell::new(None)),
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

    /// Recent incoming notifications, untracked — the banner/OSD history.
    ///
    /// A `Feed`: the history is a window by type, so neither a chatty client nor
    /// a forgotten call can grow what this process retains. The shell reacts;
    /// nothing here re-renders until it reads a signal.
    pub fn incoming(&self) -> Signal<Feed<crate::notification::Notification>> {
        self.incoming
    }

    /// Notifications the shell keeps alive (banners on screen, history).
    ///
    /// The same bounded type as [`incoming`](Self::incoming), so a client that
    /// never closes anything cannot retain an unbounded model: the oldest
    /// tracked entry is evicted instead.
    pub fn tracked(&self) -> Signal<Feed<crate::notification::Notification>> {
        self.tracked
    }

    /// Whether this process owns the daemon name.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// A notification arrived: append to both models, replacing any tracked
    /// notification with the same id (the spec's `replaces_id` semantics).
    pub fn incoming_notification(&self, notification: crate::notification::Notification) {
        self.incoming
            .update(|incoming| incoming.push(notification.clone()));
        self.tracked
            .update(|tracked| tracked.retain(|n| n.id() != notification.id()));
        self.tracked.update(|tracked| tracked.push(notification));
    }

    /// The shell closed a notification (expired, dismissed): drop it from the
    /// tracked model and tell the client (`NotificationClosed`).
    #[instrument(skip_all, fields(id = id))]
    pub fn close_notification(&self, id: u32, reason: crate::types::CloseReason) {
        let mut was_tracked = false;
        self.tracked.update(|tracked| {
            let old_len = tracked.len();
            tracked.retain(|notification| notification.id() != id);
            was_tracked = tracked.len() != old_len;
        });
        if was_tracked {
            self.emit_closed(id, reason);
        }
    }

    /// Applies one headward event from the wire daemon. Runs on the reactive
    /// thread (the bridge pump).
    pub fn apply(&self, event: &ServerEvent) {
        match event {
            ServerEvent::Notify { notification, .. } => {
                self.incoming_notification(notification.clone())
            }
            ServerEvent::Closed { id } => {
                let mut was_tracked = false;
                self.tracked.update(|tracked| {
                    let old_len = tracked.len();
                    tracked.retain(|notification| notification.id() != *id);
                    was_tracked = tracked.len() != old_len;
                });
                // Spec: the daemon answers CloseNotification by emitting
                // NotificationClosed only when a live id was actually closed.
                if was_tracked {
                    self.emit_closed(*id, crate::types::CloseReason::ClosedByCall);
                }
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
        // The bridge lives inside its pump registration; without it the
        // receiver would die here and every client Notify would be dropped.
        // The server holds the lease, so the registration ends with it.
        let lease = Subscription::new(&use_runtime(), Rc::new(move || bridge.pump()));
        *self._lease.borrow_mut() = Some(lease);

        // Capabilities stay live: the head's signal is watched on the reactive
        // thread, mirrored into the snapshot the iface reads per call.
        let capabilities = Arc::new(RwLock::new(self.capabilities.get()));
        let watch = Arc::clone(&capabilities);
        let subscription = self.capabilities.watch(move |value| {
            *watch.write() = *value;
        });
        // A second `serve` replaces the first mirror instead of adding a second one.
        if let Some(mut previous) = self.capability_watch.borrow_mut().replace(subscription) {
            previous.dispose();
        }

        let (command_sender, receiver) = std::sync::mpsc::channel();
        *self.commands.lock() = Some(command_sender);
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
        if let Some(sender) = self.commands.lock().as_ref() {
            sender.send(DaemonCommand::EmitClosed { id, reason }).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notification::{Notification, NotificationFields};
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
        Notification::new(NotificationFields {
            id,
            app_name: "app".into(),
            summary: "summary".into(),
            ..Default::default()
        })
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
            assert_eq!(left.items()[0].id(), 2);
        })
    }

    #[test]
    fn capabilities_set_after_registration_are_served() {
        with_head(|server| {
            let served = Arc::new(RwLock::new(server.capabilities.get()));
            let mirror = Arc::clone(&served);
            server.capabilities.watch(move |value| {
                *mirror.write() = *value;
            });

            server.set_capabilities(ServerCapabilities { body_markup: true, ..Default::default() });
            assert!(served
                .read()
                .wire()
                .contains(&"body-markup".to_string()));
        })
    }

    #[test]
    fn advertised_capabilities_match_enabled_features() {
        let caps = ServerCapabilities::default().wire();
        assert!(caps.contains(&"body".to_string()));
        assert!(!caps.contains(&"actions".to_string()));
        assert!(!caps.contains(&"icon-static".to_string()));

        let caps = ServerCapabilities {
            actions: true,
            image: true,
            ..Default::default()
        }
        .wire();
        assert!(caps.contains(&"actions".to_string()));
        assert!(caps.contains(&"icon-static".to_string()));
    }

    #[test]
    fn incoming_history_is_bounded() {
        with_head(|server| {
            for id in 0..256 {
                server.incoming_notification(sample(id));
            }
            assert_eq!(server.incoming().get().len(), 128);
            assert_eq!(server.incoming().get().items()[0].id(), 128);
        })
    }

    #[test]
    fn tracked_is_bounded_and_evicts_oldest() {
        // Nothing closes anything: without a bound the model would retain every
        // notification a client ever sent. It is the same collection as
        // `incoming`, so the second model cannot be the unbounded one.
        with_head(|server| {
            for id in 0..256 {
                server.incoming_notification(sample(id));
            }
            let tracked = server.tracked().get();
            assert_eq!(tracked.len(), 128, "the window, not the whole stream");
            assert_eq!(tracked.items()[0].id(), 128, "oldest evicted first");
            assert_eq!(tracked.last().map(|n| n.id()), Some(255));
        })
    }

    #[test]
    fn unknown_close_does_not_emit_closed_signal() {
        with_head(|server| {
            let (sender, receiver) = std::sync::mpsc::channel();
            *server.commands.lock() = Some(sender);
            server.apply(&ServerEvent::Closed { id: 99 });
            assert!(receiver.try_recv().is_err());
        })
    }
}
