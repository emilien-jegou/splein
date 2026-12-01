// Responsibility: NetworkManager call helpers — device lookup, connection dicts, manager jobs.

use crate::net::{NM, WIFI};
use crate::types::WifiSecurity;
use riode_toolkit_dbus::ObjectManager;

/// The wifi device that lists `ap` among its access points, or "" (the call
/// will fail loudly enough).
pub(super) fn device_for_ap(objects: &ObjectManager, ap: &str) -> Option<String> {
    let map = objects.objects().get();
    for (path, interfaces) in &map {
        let Some(wifi) = interfaces.get(WIFI) else { continue };
        let listed: Option<Vec<zbus::zvariant::OwnedObjectPath>> =
            wifi.get("AccessPoints").and_then(|value| value.clone().try_into().ok());
        if listed.is_some_and(|paths| paths.iter().any(|p| p.as_str() == ap)) {
            return Some(path.to_string());
        }
    }
    None
}

pub(super) fn connection_dict(
    security: &WifiSecurity,
    ssid: &str,
    psk: Option<&str>,
) -> zbus::zvariant::Value<'static> {
    let sv = |entries: Vec<(&str, zbus::zvariant::Value<'static>)>| {
        let s = zvariant_signature("s");
        let v = zvariant_signature("v");
        let mut dict = zbus::zvariant::Dict::new(&s, &v);
        for (key, value) in entries {
            dict.add(key.to_string(), value).ok();
        }
        zbus::zvariant::Value::Dict(dict)
    };
    let bytes = |text: &str| zbus::zvariant::Value::from(text.as_bytes().to_vec());
    let mut security_settings: Vec<(&str, zbus::zvariant::Value<'static>)> = Vec::new();
    match security {
        WifiSecurity::Sae => security_settings.push(("key-mgmt", "sae".into())),
        WifiSecurity::Wpa2Psk | WifiSecurity::WpaPsk => {
            security_settings.push(("key-mgmt", "wpa-psk".into()))
        }
        _ => {}
    }
    if let Some(psk) = psk {
        security_settings.push(("psk", zbus::zvariant::Value::from(psk.to_string())));
    }
    sv(vec![
        ("802-11-wireless", sv(vec![("ssid", bytes(ssid))])),
        ("802-11-wireless-security", sv(security_settings)),
    ])
}

pub(super) fn zvariant_signature(text: &str) -> zbus::zvariant::Signature {
    zbus::zvariant::Signature::try_from(text).expect("static signature")
}

/// Runs `job` with a fresh manager proxy on its own thread. The connection
/// outlives the proxy inside this scope; each job connects fresh (the blocking
/// connection owns its internal thread, so per-job connections are cheap).
pub(super) fn with_manager(job: impl FnOnce(&zbus::blocking::Proxy) + Send + 'static) {
    std::thread::spawn(move || {
        let Ok(conn) = zbus::blocking::connection::Connection::system() else {
            tracing::warn!(target: "riode::toolkit", "no system bus");
            return;
        };
        let Ok(proxy) = zbus::blocking::Proxy::new(&conn, NM, "/org/freedesktop/NetworkManager", NM)
        else {
            tracing::warn!(target: "riode::toolkit", "no manager proxy");
            return;
        };
        job(&proxy);
    });
}
