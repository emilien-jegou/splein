// Responsibility: The xdg-desktop-portal Settings conversation and head.

use crate::types::{Appearance, ColorScheme, XdgEvent};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{Availability, BridgeSender};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
pub(crate) const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
pub(crate) const SETTINGS_IFACE: &str = "org.freedesktop.portal.Settings";
/// The settings namespace holding color-scheme and accent-color.
pub const APPEARANCE_NS: &str = "org.freedesktop.appearance";

/// The portal appearance head: color scheme + accent, live.
#[derive(Clone)]
pub struct PortalSettings {
    appearance: Signal<Appearance>,
    available: Availability,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl PortalSettings {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: defaults, unavailable. Tests feed [`XdgEvent`]s
    /// through [`PortalSettings::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            appearance: Signal::new(Rc::clone(&runtime), Appearance::default()),
            available: Availability::new(runtime),
        }
    }

    /// The full appearance state (scheme + accent) as one signal.
    pub fn appearance(&self) -> Signal<Appearance> {
        self.appearance
    }

    /// The user's light/dark preference.
    pub fn color_scheme(&self) -> riode_core::reactive::Computed<ColorScheme> {
        self.appearance.map(|a| a.color_scheme)
    }

    /// Whether the portal answered; false means fall back to a hardcoded theme.
    pub fn available(&self) -> Availability {
        self.available.clone()
    }

    /// Applies one portal event. Runs on the reactive thread.
    pub fn handle(&self, event: &XdgEvent) {
        match event {
            // The initial sync landed: the portal is present and usable.
            XdgEvent::Appearance(appearance) => {
                self.appearance.set(appearance.clone());
                self.available.set_available(true);
                self.available.set_ready(true);
            }
            XdgEvent::SettingChanged {
                namespace,
                key,
                value,
            } => {
                if namespace != APPEARANCE_NS {
                    return;
                }
                match key.as_str() {
                    "color-scheme" => {
                        let scheme = value
                            .downcast_ref::<u32>()
                            .map(ColorScheme::from_u32)
                            .unwrap_or_default();
                        self.appearance.update(|a| a.color_scheme = scheme);
                    }
                    "accent-color" => {
                        if let Some(accent) = parse_accent(value) {
                            self.appearance.update(|a| a.accent = Some(accent));
                        }
                    }
                    _ => {}
                }
            }
            XdgEvent::Gone => self.available.set_available(false),
        }
    }
}

/// Parses the (ddd) accent triple out of a variant value.
fn parse_accent(value: &zbus::zvariant::OwnedValue) -> Option<(f64, f64, f64)> {
    <(f64, f64, f64)>::try_from(value.clone()).ok()
}

/// Reads the appearance namespace over a blocking connection (backend thread).
pub fn read_appearance(
    conn: &riode_toolkit_dbus::DBusConnection,
) -> Result<Appearance, riode_toolkit_common::HookError> {
    let proxy = zbus::blocking::Proxy::new(
        conn.raw(),
        PORTAL_DEST,
        zbus::zvariant::ObjectPath::try_from(PORTAL_PATH).expect("portal path"),
        SETTINGS_IFACE,
    )
    .map_err(|e| riode_toolkit_common::HookError::Backend(format!("portal proxy: {e}")))?;
    let namespaces: std::collections::HashMap<String, Vec<String>> =
        [(APPEARANCE_NS.to_string(), vec![
            "color-scheme".to_string(),
            "accent-color".to_string(),
        ])]
        .into();
    let reply: std::collections::HashMap<String, std::collections::HashMap<
        String,
        zbus::zvariant::OwnedValue,
    >> = proxy
        .call("ReadAll", &(&namespaces,))
        .map_err(|e| riode_toolkit_common::HookError::Backend(format!("ReadAll: {e}")))?;
    let values = reply.get(APPEARANCE_NS);
    Ok(Appearance {
        color_scheme: values
            .and_then(|m| m.get("color-scheme"))
            .and_then(|value| value.downcast_ref::<u32>().ok())
            .map(ColorScheme::from_u32)
            .unwrap_or_default(),
        accent: values.and_then(|m| m.get("accent-color")).and_then(parse_accent),
    })
}

/// Subscribes to `SettingChanged` on a backend thread, forwarding onto the
/// bridge sender. Blocks the calling thread.
pub fn watch_settings(
    conn: &riode_toolkit_dbus::DBusConnection,
    sender: BridgeSender<XdgEvent>,
) {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(PORTAL_DEST)
        .expect("valid sender")
        .interface(SETTINGS_IFACE)
        .expect("valid interface")
        .member("SettingChanged")
        .expect("valid member")
        .build();
    let Ok(stream) = zbus::blocking::MessageIterator::for_match_rule(rule, conn.raw(), None) else {
        // Without the subscription the head would freeze "available" forever
        // (the initial sync already landed) — degrade instead.
        sender.emit(XdgEvent::Gone);
        return;
    };
    for message in stream.flatten() {
        let body = message.body();
        let Ok((namespace, key, value)) = body.deserialize::<(
            String,
            String,
            zbus::zvariant::OwnedValue,
        )>() else {
            continue;
        };
        sender.emit(XdgEvent::SettingChanged {
            namespace,
            key,
            value,
        });
    }
    sender.emit(XdgEvent::Gone);
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::ambient_guard;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Regression: the initial sync set the appearance but never the
    /// availability head, so a working portal still read as unavailable.
    #[test]
    fn the_first_synced_appearance_marks_the_portal_available() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let portal = PortalSettings::new(runtime);
        assert!(!portal.available().available().get());
        portal.handle(&XdgEvent::Appearance(Appearance::default()));
        assert!(portal.available().available().get());
        assert!(portal.available().ready().get());
        // and the portal going away degrades the head again
        portal.handle(&XdgEvent::Gone);
        assert!(!portal.available().available().get());
    }
}
