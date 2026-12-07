// Responsibility: The PropertiesChanged watch's backend thread — subscribe, sync, relay.

use crate::cancel::{Cancel, Cancelled};
use crate::connection::{DBusConnection};
use crate::property_group::PropertyEvent;
use crate::connection::{blocking_proxy, fetch_one};
use riode_toolkit_common::BridgeSender;
use std::collections::HashMap;
use std::thread;
use futures_lite::StreamExt as _;
use zbus::zvariant::{OwnedValue};

/// The backend thread: wait for the daemon, subscribe, GetAll, then relay
/// changes for as long as the stream lives.
#[allow(clippy::too_many_arguments)] // (sender, conn, dest, path, iface, cancel) — a struct would just re-list them
pub(super) fn spawn_collector(
    sender: BridgeSender<PropertyEvent>,
    conn: &DBusConnection,
    destination: &str,
    path: &str,
    interface: &str,
    cancel: Cancel,
) {
    let destination = destination.to_string();
    let path = path.to_string();
    let interface = interface.to_string();
    let conn_owned = conn.clone();
    thread::spawn(move || {
        let conn = conn_owned;
        // A daemon that starts after the hook is picked up here; no daemon
        // (or a dead connection) degrades the hook.
        if !conn.wait_for_name(&destination) || cancel.is_cancelled() {
            if !cancel.is_cancelled() {
                sender.emit(PropertyEvent::Gone);
            }
            return;
        }
        // Subscribe before the initial GetAll: a change landing in the sync
        // window queues on this stream and applies after the sync — nothing
        // is lost (the quickshell rule; quickshell subscribes first too).
        let stream = match changes_stream(&conn, &destination, &path) {
            Ok(stream) => stream,
            Err(_) => {
                sender.emit(PropertyEvent::Gone);
                return;
            }
        };
        if !collect_sync(&conn, &sender, &destination, &path, &interface) {
            if !cancel.is_cancelled() {
                sender.emit(PropertyEvent::Gone);
            }
            return;
        }
        relay_changes(&conn, &sender, &destination, &path, &interface, stream, &cancel);
        // The stream ended: the daemon or the connection is gone — unless a
        // `dispose()` ended it, in which case the head is already degraded.
        if !cancel.is_cancelled() {
            sender.emit(PropertyEvent::Gone);
        }
    });
}

/// The `PropertiesChanged` stream for one object: a match rule on the
/// `org.freedesktop.DBus.Properties` interface — the signal's own interface —
/// never the watched interface. zbus filters a proxy-based `receive_signal`
/// by the proxy's interface, which would match nothing.
fn changes_stream(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
) -> Result<zbus::MessageStream, riode_toolkit_common::HookError> {
    let mut builder = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .expect("valid interface")
        .member("PropertiesChanged")
        .expect("valid member")
        .path(path)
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
        tracing::warn!(target: "riode::toolkit", "change stream: {e}");
        riode_toolkit_common::HookError::Backend(format!("change stream: {e}"))
    })
}

fn collect_sync(
    conn: &DBusConnection,
    sender: &BridgeSender<PropertyEvent>,
    destination: &str,
    path: &str,
    interface: &str,
) -> bool {
    let result = retry_sync(3, std::time::Duration::from_millis(100), || {
        // `GetAll` is a method of `org.freedesktop.DBus.Properties`, and the interface whose
        // properties are wanted is its *argument*. Addressing it to the watched interface instead
        // works on the GDBus-based services every desktop ships — they answer both spellings — and
        // fails on a strict peer, which is what a fixture made of zbus's own object server is.
        // Found by `tests/fake_bus.rs`, which is the reason that fixture exists.
        let proxy = blocking_proxy(conn, destination, path, "org.freedesktop.DBus.Properties")
            .map_err(|error| error.to_string())?;
        proxy
            .call::<_, _, HashMap<String, OwnedValue>>("GetAll", &(interface))
            .map_err(|error| error.to_string())
    });
    match result {
        Ok(all) => {
            sender.emit(PropertyEvent::Sync(all));
            true
        }
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", "get_all failed after retries: {error}");
            false
        }
    }
}

fn retry_sync<T, E>(
    attempts: usize,
    delay: std::time::Duration,
    mut operation: impl FnMut() -> Result<T, E>,
) -> Result<T, E> {
    for attempt in 0..attempts {
        match operation() {
            Ok(value) => return Ok(value),
            Err(error) if attempt + 1 == attempts => return Err(error),
            Err(_) => thread::sleep(delay),
        }
    }
    unreachable!("sync retry requires at least one attempt")
}

#[allow(clippy::too_many_arguments)] // one struct would just re-list the same fields
fn relay_changes(
    conn: &DBusConnection,
    sender: &BridgeSender<PropertyEvent>,
    destination: &str,
    path: &str,
    interface: &str,
    mut stream: zbus::MessageStream,
    cancel: &Cancel,
) {
    loop {
        // Cancellation races the wait: a disposed group stops waiting within
        // a timer tick instead of parking on `next` until the next message.
        let message = match cancel.race(stream.next()) {
            Ok(None) => break, // stream ended: the daemon or connection is gone
            Ok(Some(Ok(message))) => message,
            Ok(Some(Err(error))) => {
                tracing::warn!(target: "riode::toolkit", "change stream: {error}");
                continue; // one bad frame degrades one signal, never the watch
            }
            Err(Cancelled) => return,
        };
        // PropertiesChanged(s interface, a{sv} changed_properties, as invalidated)
        let Ok((emitted, mut changed, invalidated)) = message
            .body()
            .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        else {
            continue;
        };
        if emitted != interface {
            continue; // another interface's change on the same object
        }
        // Invalidated properties are re-read, never guessed: the spec withholds
        // the value, so a stale reading must not survive in the map.
        let mut failed_reads = Vec::new();
        for name in invalidated {
            if let Some(value) = fetch_one(conn, destination, path, interface, &name) {
                changed.insert(name, value);
            } else {
                failed_reads.push(name);
            }
        }
        if !changed.is_empty() {
            sender.emit(PropertyEvent::Changed(changed));
        }
        if !failed_reads.is_empty() {
            sender.emit(PropertyEvent::Invalidated(failed_reads));
        }
    }
}
