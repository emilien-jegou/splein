// Responsibility: power-profiles-daemon as reactive state (feature `power-profiles`).

use crate::types::{Degradation, PowerProfile};
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::{BusKind, DBusObject, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;
use tracing::instrument;
use riode_toolkit_dbus::OwnedValue;

/// Power profiles: the active profile, its availability, degradation, and the
/// setter. Separate hook, own daemon, own gate — exactly quickshell's split.
#[derive(Clone)]
pub struct PowerProfiles {
    group: PropertyGroup,
    profile: Computed<PowerProfile>,
    degradation: Computed<Degradation>,
    has_performance: Computed<bool>,
    availability: Availability,
}

/// A fresh power-profiles head, live over the system bus. Without the daemon the head reads `Balanced` and stays available-false until sync.
pub fn use_power_profiles(runtime: Rc<RefCell<ReactiveRuntime>>) -> PowerProfiles {
    let group = PropertyGroup::subscribe(
        Rc::clone(&runtime),
        BusKind::System,
        DBusObject::new(
            "org.freedesktop.UPower.PowerProfiles",
            "/org/freedesktop/UPower/PowerProfiles",
        )
        .interface("org.freedesktop.UPower.PowerProfiles"),
    );
    let profile_group = group.clone();
    let profile = Computed::new(Rc::clone(&runtime), move || {
        profile_group
            .get::<String>("ActiveProfile")
            .map(|wire| PowerProfile::from_wire(&wire))
            .unwrap_or_default()
    });
    let degraded_group = group.clone();
    let degradation = Computed::new(Rc::clone(&runtime), move || {
        degraded_group
            .get::<String>("PerformanceDegraded")
            .map(|wire| Degradation::from_wire(&wire))
            .unwrap_or_default()
    });
    let available_group = group.clone();
    let has_performance = Computed::new(Rc::clone(&runtime), move || {
        available_group
            .get::<OwnedValue>("Profiles")
            .map(profiles_wire_has_performance)
            .unwrap_or(true)
    });
    PowerProfiles {
        availability: group.availability(),
        profile,
        degradation,
        has_performance,
        group,
    }
}

/// `Profiles` is `aa{ss}` — one dict per profile with a `Profile` key. A wire
/// value we cannot read counts as available (fail open: show the switch).
fn profiles_wire_has_performance(wire: OwnedValue) -> bool {
    let value = zbus::zvariant::Value::from(wire);
    let Ok(array) = zbus::zvariant::Array::try_from(value) else {
        return true;
    };
    array.iter().any(|entry| {
        let Ok(dict) = zbus::zvariant::Dict::try_from(entry.clone()) else {
            return false;
        };
        let mut found = false;
        for (key, value) in dict.iter() {
            let key_ok = <String>::try_from(key.clone()).is_ok_and(|key| key == "Profile");
            let value_ok = <String>::try_from(value.clone()).is_ok_and(|v| v == "performance");
            if key_ok && value_ok {
                found = true;
                break;
            }
        }
        found
    })
}

impl PowerProfiles {
    /// The active profile (defaults to `Balanced` until the daemon syncs).
    pub fn profile(&self) -> Computed<PowerProfile> {
        self.profile.clone()    }

    /// Why the performance profile is currently degraded, if it is.
    pub fn degradation(&self) -> Computed<Degradation> {
        self.degradation.clone()    }

    /// Whether the system offers a performance profile at all (false on
    /// platforms where power-profiles-daemon hides it).
    pub fn has_performance(&self) -> Computed<bool> {
        self.has_performance.clone()    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Asks the daemon to switch profiles. Fire-and-forget: the confirmed
    /// value arrives through the property change. Confirmations are UI work.
    #[instrument(skip_all, fields(profile = profile.to_wire()))]
    pub fn set_profile(&self, profile: PowerProfile) {
        let wire = profile.to_wire().to_string();
        std::thread::spawn(move || match connect_and_set(&wire) {
            Ok(()) => {}
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "SetActiveProfile {wire}: {error}")
            }
        });
    }

    /// The raw property group (tests, holds work later).
    pub fn group(&self) -> &PropertyGroup {
        &self.group
    }
}

fn connect_and_set(wire: &str) -> zbus::Result<()> {
    let conn = zbus::blocking::connection::Connection::system()?;
    let proxy = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
        "org.freedesktop.UPower.PowerProfiles",
    )?;
    let _: () = proxy.call("SetActiveProfile", &wire.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire_profiles(entries: &[&str]) -> OwnedValue {
        // `aa{ss}` — one dict per profile with a `Profile` key
        let maps: Vec<std::collections::HashMap<String, String>> = entries
            .iter()
            .map(|profile| [("Profile".to_string(), profile.to_string())].into())
            .collect();
        OwnedValue::try_from(zbus::zvariant::Value::from(maps)).expect("wire")
    }

    #[test]
    fn the_profiles_wire_scan_finds_performance() {
        let wire = wire_profiles(&["balanced", "performance"]);
        assert!(profiles_wire_has_performance(wire));
    }

    #[test]
    fn a_wire_without_performance_fails_closed() {
        let wire = wire_profiles(&["balanced", "power-saver"]);
        assert!(!profiles_wire_has_performance(wire));
        // unreadable wire values fail OPEN (the switch stays visible)
        assert!(profiles_wire_has_performance(OwnedValue::from(0u32)));
    }
}
