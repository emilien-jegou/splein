// Responsibility: Hermetic tests for the notification server head — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_notifications::{
    CloseReason, Notification, NotificationServer, ServerCapabilities, ServerEvent,
    Urgency,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

fn server() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, NotificationServer) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let server = NotificationServer::new(Rc::clone(&runtime));
    (runtime, ambient, server)
}

fn notification(id: u32, urgency: Urgency) -> Notification {
    Notification::new(
        id,
        "app".into(),
        "".into(),
        "Summary".into(),
        "Body".into(),
        urgency,
        Vec::new(),
        HashMap::new(),
        None,
        false,
        None,
    )
}

#[test]
fn capabilities_are_the_spec_strings() {
    let (_rt, _ambient, server) = server();
    server.set_capabilities(ServerCapabilities {
        body_markup: true,
        actions: true,
        inline_reply: false,
        image: false,
    });
    let wire = server.capabilities().get().wire();
    assert!(wire.contains(&"body-markup".to_string()));
    assert!(wire.contains(&"actions".to_string()));
    assert!(wire.contains(&"body".to_string()));
    assert!(!wire.contains(&"inline-reply".to_string()));
}

#[test]
fn an_incoming_notification_lands_on_both_models() {
    let (_rt, _ambient, server) = server();
    server.incoming_notification(notification(1, Urgency::Normal));
    assert_eq!(server.incoming().get().len(), 1);
    assert_eq!(server.tracked().get().len(), 1);
    assert_eq!(server.incoming().get()[0].urgency(), Urgency::Normal);
}

#[test]
fn a_close_removes_the_tracked_instance() {
    let (_rt, _ambient, server) = server();
    server.incoming_notification(notification(1, Urgency::Normal));
    server.incoming_notification(notification(2, Urgency::Critical));
    server.close_notification(1, CloseReason::Dismissed);
    let tracked = server.tracked().get();
    assert_eq!(tracked.len(), 1);
    assert_eq!(tracked[0].id(), 2);
}

#[test]
fn urgency_reads_the_wire_values() {
    assert_eq!(Urgency::from_wire(0), Urgency::Low);
    assert_eq!(Urgency::from_wire(1), Urgency::Normal);
    assert_eq!(Urgency::from_wire(2), Urgency::Critical);
    // Out-of-band urgency degrades to Normal, never panics.
    assert_eq!(Urgency::from_wire(9), Urgency::Normal);
}

#[test]
fn action_pairs_read_the_wire_array() {
    // actions arrive as [id, label, id, label, …]; a dangling id is dropped.
    let pairs = riode_toolkit_notifications::action_pairs(&[
        "default".to_string(),
        "Open".to_string(),
        "dangling".to_string(),
    ]);
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].id, "default");
    assert_eq!(pairs[0].label, "Open");
}

/// The exact wiring `register` uses: the wire iface's bridge drain lives in
/// the pump registry, so a client's `Notify` reaches the models when the host
/// pumps — without it the receiver dies and every event is dropped.
#[test]
fn a_wire_notify_flows_through_the_pump() {
    let (runtime, _ambient, server) = server();
    let (bridge, sender) = riode_toolkit_common::Bridge::<ServerEvent>::channel();
    bridge.on_event({
        let server = server.clone();
        move |event| server.apply(event)
    });
    riode_toolkit_common::pump::register(&runtime, Rc::new(move || bridge.pump()));

    sender.emit(ServerEvent::Notify {
        id: 7,
        notification: notification(7, Urgency::Normal),
    });
    riode_toolkit_common::pump_all(&runtime);

    assert_eq!(server.tracked().get().len(), 1);
    assert_eq!(server.incoming().get().len(), 1);
    assert_eq!(server.tracked().get()[0].id(), 7);
}
