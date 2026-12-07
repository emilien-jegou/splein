// Responsibility: The ObjectManager watch's backend thread — subscribe, collect, relay.

use crate::cancel::{Cancel, Cancelled};
use crate::connection::{DBusConnection, fetch_property, manager_proxy};
use crate::object_manager::{ManagedObjects, ObjectEvent};
use riode_toolkit_common::{BridgeSender, HookError};
use std::collections::HashMap;
use std::thread;
use futures_lite::StreamExt as _;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// The backend thread: wait for the daemon, subscribe, GetManagedObjects, then
/// relay tree events for as long as the stream lives.
pub(super) fn spawn_collector(
    sender: BridgeSender<ObjectEvent>,
    conn: DBusConnection,
    destination: &str,
    path: &str,
    cancel: Cancel,
) {
    let destination = destination.to_string();
    let path = path.to_string();
    thread::spawn(move || {
        // A daemon that starts after the hook is picked up here; no daemon
        // (or a dead connection) degrades the hook.
        if !conn.wait_for_name(&destination) || cancel.is_cancelled() {
            if !cancel.is_cancelled() {
                sender.emit(ObjectEvent::Gone);
            }
            return;
        }
        // One rule, every tree event, registered before the initial
        // GetManagedObjects: `InterfacesAdded`/`InterfacesRemoved` and the
        // `PropertiesChanged` relay (the BlueZ gotcha — property updates ride
        // `org.freedesktop.DBus.Properties` on each object's own path, not the
        // object-manager signals) all queue on this stream, so nothing in the
        // sync window is lost. Dispatch is by header member.
        let Ok(stream) = events_stream(&conn, &destination, &path) else {
            sender.emit(ObjectEvent::Gone);
            return;
        };
        collect_objects(&conn, &sender, &destination, &path);
        relay_events(&conn, &sender, &destination, stream, &cancel);
        // The stream ended: the daemon or the connection is gone — unless a
        // `dispose()` ended it, in which case the head is already degraded.
        if !cancel.is_cancelled() {
            sender.emit(ObjectEvent::Gone);
        }
    });
}

fn events_stream(conn: &DBusConnection, destination: &str, path: &str) -> Result<zbus::MessageStream, HookError> {
    let mut builder = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path_namespace(path)
        .expect("valid path");
    // Match rules are a bus-daemon feature; on p2p the peer is the only
    // possible sender, so the filter would be vacuous anyway.
    if !conn.is_p2p() {
        builder = builder.sender(destination).expect("valid sender");
    }
    zbus::block_on(zbus::MessageStream::for_match_rule(
        builder.build(),
        conn.connection().inner(),
        None,
    ))
    .map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "event stream: {e}");
        HookError::Backend(format!("event stream: {e}"))
    })
}

fn collect_objects(conn: &DBusConnection, sender: &BridgeSender<ObjectEvent>, destination: &str, path: &str) {
    let Ok(proxy) = manager_proxy(conn, destination, path) else {
        return;
    };
    match proxy.call::<_, _, ManagedObjects>("GetManagedObjects", &()) {
        Ok(objects) => sender.emit(ObjectEvent::Sync(objects)),
        Err(error) => tracing::warn!(target: "riode::toolkit", "get_managed_objects: {error}"),
    }
}

fn relay_events(
    conn: &DBusConnection,
    sender: &BridgeSender<ObjectEvent>,
    destination: &str,
    mut stream: zbus::MessageStream,
    cancel: &Cancel,
) {
    loop {
        // Cancellation races the wait: a disposed watch stops waiting within
        // a timer tick instead of parking on `next` until the next signal.
        let message = match cancel.race(stream.next()) {
            Ok(None) => break, // stream ended: the daemon or connection is gone
            Ok(Some(Ok(message))) => message,
            Ok(Some(Err(error))) => {
                tracing::warn!(target: "riode::toolkit", "event stream: {error}");
                continue; // one bad frame degrades one signal, never the watch
            }
            Err(Cancelled) => return,
        };
        let Some(member) = message.header().member().map(|m| m.to_string()) else { continue };
        let events = match member.as_str() {
            "InterfacesAdded" => parse_added(&message).into_iter().collect(),
            "InterfacesRemoved" => parse_removed(&message).into_iter().collect(),
            "PropertiesChanged" => parse_changed(conn, destination, &message),
            _ => Vec::new(), // another signal in the namespace; not ours to relay
        };
        for event in events {
            sender.emit(event);
        }
    }
}

fn parse_added(message: &zbus::message::Message) -> Option<ObjectEvent> {
    // InterfacesAdded(o path, a{sa{sv}} interfaces) — full interface state.
    let (path, interfaces) = message
        .body()
        .deserialize::<(OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>)>()
        .ok()?;
    Some(ObjectEvent::Added(path, interfaces))
}

fn parse_removed(message: &zbus::message::Message) -> Option<ObjectEvent> {
    // InterfacesRemoved(o path, as interfaces)
    let (path, interfaces) = message.body().deserialize::<(OwnedObjectPath, Vec<String>)>().ok()?;
    Some(ObjectEvent::Removed(path, interfaces))
}

fn parse_changed(
    conn: &DBusConnection,
    destination: &str,
    message: &zbus::message::Message,
) -> Vec<ObjectEvent> {
    // PropertiesChanged(s interface, a{sv} changed_properties, as invalidated)
    let (interface, mut changed, invalidated) = match message
        .body()
        .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
    {
        Ok(decoded) => decoded,
        Err(_) => return Vec::new(),
    };
    let Some(path) = message.header().path().map(|path| path.to_string()) else {
        return Vec::new();
    };
    // Invalidated properties are re-read, never guessed: the spec withholds
    // the value, so a stale reading must not survive in the tree.
    let mut failed = Vec::new();
    for name in invalidated {
        match fetch_property(conn, destination, &path, &interface, &name) {
            Some(value) => {
                changed.insert(name, value);
            }
            None => failed.push(name),
        }
    }
    let Ok(path) = OwnedObjectPath::try_from(path) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    if !changed.is_empty() {
        events.push(ObjectEvent::Changed(path.clone(), interface.clone(), changed));
    }
    if !failed.is_empty() {
        events.push(ObjectEvent::Invalidated(path, interface, failed));
    }
    events
}
