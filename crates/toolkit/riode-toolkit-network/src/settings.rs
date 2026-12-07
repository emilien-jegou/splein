// Responsibility: Saved NM connections — list, forget. Secrets never surface here.

use riode_toolkit_common::BridgeSender;
use riode_toolkit_dbus::DBusConnection;
use tracing::instrument;

/// A saved connection profile (what `nmcli connection show` lists).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedProfile {
    /// Human name (`Id`).
    pub id: String,
    pub uuid: String,
    /// NM type (`802-11-wireless`, `802-3-ethernet`, …).
    pub kind: String,
    pub path: String,
}

/// Reads the saved profiles. Runs on a backend thread; the result lands
/// through the bridge as a [`crate::net::NetworkEvent::SavedProfiles`].
#[instrument(skip_all, fields(service = "nm-settings"))]
pub(crate) fn fetch_saved_profiles(conn: &DBusConnection, sender: BridgeSender<super::net::NetworkEvent>) {
    let settings = conn.proxy(
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager/Settings",
        "org.freedesktop.NetworkManager.Settings",
    );
    let Ok(settings) = settings else {
        tracing::warn!(target: "riode::toolkit", "settings proxy unavailable");
        sender.emit(super::net::NetworkEvent::SavedProfiles(Vec::new()));
        return;
    };
    let paths: zbus::Result<Vec<zbus::zvariant::OwnedObjectPath>> =
        settings.call("ListConnections", &());
    let Ok(paths) = paths else {
        sender.emit(super::net::NetworkEvent::SavedProfiles(Vec::new()));
        return;
    };
    let profiles = paths
        .iter()
        .filter_map(|path| read_profile(conn, path))
        .collect();
    sender.emit(super::net::NetworkEvent::SavedProfiles(profiles));
}

fn read_profile(
    conn: &DBusConnection,
    path: &zbus::zvariant::OwnedObjectPath,
) -> Option<SavedProfile> {
    let proxy = conn
        .proxy(
            "org.freedesktop.NetworkManager",
            &path.to_string(),
            "org.freedesktop.NetworkManager.Settings.Connection",
        )
        .ok()?;
    let settings: zbus::zvariant::OwnedValue =
        proxy.call("GetSettings", &()).ok()?;
    let settings = zbus::zvariant::Dict::try_from(zbus::zvariant::Value::from(settings)).ok()?;
    let connection =
        settings.get::<&str, &zbus::zvariant::Dict>(&"connection").ok().flatten()?;
    let text = |key: &str| -> Option<String> {
        connection
            .get::<&str, String>(&key)
            .ok()?
    };
    Some(SavedProfile {
        id: text("id")?,
        uuid: text("uuid")?,
        kind: text("type")?,
        path: path.to_string(),
    })
}

/// Deletes a saved profile. Fire-and-forget; the refreshed list lands through
/// the bridge (the caller re-fetches after the delete).
#[instrument(skip_all, fields(profile = path))]
pub(crate) fn forget(
    conn: DBusConnection,
    path: String,
    sender: BridgeSender<super::net::NetworkEvent>,
) {
    std::thread::spawn(move || {
        let deleted = match conn.proxy(
            "org.freedesktop.NetworkManager",
            &path,
            "org.freedesktop.NetworkManager.Settings.Connection",
        ) {
            Ok(proxy) => proxy.call::<&str, _, ()>("DeleteConnection", &()),
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "forget connection: {error}");
                return;
            }
        };
        match deleted {
            Ok(()) => fetch_saved_profiles(&conn, sender),
            Err(error) => tracing::warn!(target: "riode::toolkit", "forget connection: {error}"),
        }
    });
}
