// Responsibility: The live UPower backend — service calls and add/remove signals on a thread.

use crate::power::PowerEvent;
use riode_toolkit_common::BridgeSender;
use riode_toolkit_dbus::DBusConnection;
use tracing::instrument;
use zbus::zvariant::OwnedObjectPath;

/// The UPower service conversation, run on a backend thread.
///
/// Emits [`PowerEvent`]s through the bridge; never touches signals directly.
/// UPower is DBus-activatable: the service calls below start it when it is
/// installed but not yet running, so the name is never pre-gated with
/// `ListNames` (that would only see running names). `Gone` means the calls
/// themselves failed — an absent or unactivatable daemon.
#[instrument(skip_all, fields(service = "upower"))]
pub(crate) fn run(conn: &DBusConnection, sender: BridgeSender<PowerEvent>) {
    let proxy = service_proxy(conn);
    if let Some(path) = call_display_device(&proxy) {
        sender.emit(PowerEvent::DisplayDevice(path));
    }
    match call_enumerate(&proxy) {
        Ok(paths) => sender.emit(PowerEvent::Devices(paths)),
        Err(error) => {
            // The activation attempt failed too: no daemon to talk to.
            tracing::warn!(target: "riode::toolkit", "EnumerateDevices: {error}");
            sender.emit(PowerEvent::Gone);
        }
    }

    watch_device_signals(conn, "DeviceAdded", PowerEvent::DeviceAdded, sender.clone());
    watch_device_signals(conn, "DeviceRemoved", PowerEvent::DeviceRemoved, sender);
}

fn service_proxy<'c>(conn: &'c DBusConnection) -> zbus::blocking::Proxy<'c> {
    zbus::blocking::Proxy::new(
        conn.raw(),
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
    )
    .expect("UPower service proxy")
}

fn call_display_device(proxy: &zbus::blocking::Proxy) -> Option<String> {
    let path: zbus::Result<OwnedObjectPath> = proxy.call("GetDisplayDevice", &());
    match path {
        Ok(path) => Some(path.to_string()),
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", "GetDisplayDevice: {error}");
            None
        }
    }
}

fn call_enumerate(
    proxy: &zbus::blocking::Proxy,
) -> zbus::Result<Vec<String>> {
    let paths: zbus::Result<Vec<OwnedObjectPath>> = proxy.call("EnumerateDevices", &());
    paths.map(|paths| paths.iter().map(|p| p.to_string()).collect())
}

/// One blocking signal iterator per signal name; each thread just forwards
/// paths as they arrive. The bridge panics-isolate downstream.
fn watch_device_signals(
    conn: &DBusConnection,
    name: &'static str,
    wrap: fn(String) -> PowerEvent,
    sender: BridgeSender<PowerEvent>,
) {
    let conn = conn.clone();
    thread_build(move || {
        let proxy = zbus::blocking::Proxy::new(
            conn.raw(),
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.UPower",
        )
        .expect("signal proxy");
        let stream = proxy.receive_signal(name).expect("signal stream");
        for message in stream {
            let Ok((path,)) = message.body().deserialize::<(OwnedObjectPath,)>() else {
                continue;
            };
            sender.emit(wrap(path.to_string()));
        }
    });
}

fn thread_build(job: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name("riode-upower-watch".into())
        .spawn(job)
        .expect("spawn upower watcher");
}
