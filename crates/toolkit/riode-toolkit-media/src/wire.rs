// Responsibility: The MPRIS commands as jobs — the blocking bus calls, off the reactive thread.

// One door for every player command, for the reason BlueZ has one: a
// `thread::spawn` per verb has no bound, no queue and no refusal. `run` submits
// to the runtime's executor, so a burst is a logged refusal rather than a thread
// per pixel.

use riode_toolkit_common::{executor_of, Latest, Runtime};

/// The object path MPRIS players serve.
pub(crate) const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
/// The player control interface (playback state, verbs).
pub(crate) const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
/// The root interface (Identity, DesktopEntry).
pub(crate) const ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";

/// Runs one player verb (`Play`, `Pause`, `Next`, …) on the runtime's executor.
pub(crate) fn call(runtime: &Runtime, name: &str, method: &'static str) {
    let name = name.to_string();
    run(runtime, move || {
        with_player(&name, move |proxy| {
            if let Err(error) = proxy.call::<&str, _, ()>(method, &()) {
                tracing::warn!(target: "riode::toolkit", "{method}: {error}");
            }
        });
    });
}

/// Drains a volume drag onwards: one job writes the newest value until the slot
/// is empty, so a hundred calls during one gesture are a handful of bus writes.
pub(crate) fn drain_volume(runtime: &Runtime, name: &str, drag: &Latest<f64>) {
    let drag = drag.clone();
    let name = name.to_string();
    run(runtime, move || {
        while let Some(volume) = drag.take() {
            write_volume(&name, volume);
        }
    });
}

fn write_volume(name: &str, volume: f64) {
    with_properties_proxy(name, move |proxy| {
        let call: zbus::Result<()> = proxy.call(
            "Set",
            &(
                PLAYER_INTERFACE,
                "Volume",
                zbus::zvariant::Value::from(volume),
            ),
        );
        if let Err(error) = call {
            tracing::warn!(target: "riode::toolkit", "set volume: {error}");
        }
    });
}

fn run(runtime: &Runtime, job: impl FnOnce() + Send + 'static) {
    if let Err(error) = executor_of(runtime).submit(job) {
        tracing::warn!(target: "riode::toolkit", "mpris: command refused: {error}");
    }
}

/// Runs `job` with a player proxy; the connection outlives the proxy inside this
/// scope.
fn with_player(name: &str, job: impl FnOnce(&zbus::blocking::Proxy)) {
    let Ok(conn) = zbus::blocking::connection::Connection::session() else {
        tracing::warn!(target: "riode::toolkit", "{name}: no session bus");
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(&conn, name, PLAYER_PATH, PLAYER_INTERFACE) else {
        tracing::warn!(target: "riode::toolkit", "{name}: no player proxy");
        return;
    };
    job(&proxy);
}

/// Runs `job` with an `org.freedesktop.DBus.Properties` proxy — property *writes*
/// (`Set`) live there, not on the player interface.
fn with_properties_proxy(name: &str, job: impl FnOnce(&zbus::blocking::Proxy)) {
    let Ok(conn) = zbus::blocking::connection::Connection::session() else {
        tracing::warn!(target: "riode::toolkit", "{name}: no session bus");
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &conn,
        name,
        PLAYER_PATH,
        "org.freedesktop.DBus.Properties",
    ) else {
        tracing::warn!(target: "riode::toolkit", "{name}: no properties proxy");
        return;
    };
    job(&proxy);
}
