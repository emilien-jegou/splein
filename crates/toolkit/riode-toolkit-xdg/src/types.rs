// Responsibility: XDG appearance types — the portal's color-scheme surface.

/// The portal's `color-scheme` preference, wire order per the spec.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorScheme {
    /// The user expressed no preference.
    #[default]
    NoPreference,
    /// The user prefers a dark look.
    Dark,
    /// The user prefers a light look.
    Light,
}

impl ColorScheme {
    /// From the portal's wire uint32 (0 none, 1 dark, 2 light).
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Dark,
            2 => Self::Light,
            _ => Self::NoPreference,
        }
    }
}

/// Portal appearance state: the color scheme plus the accent color, when
/// the desktop provides one (the `accent-color` key, a (ddd) triple).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    pub color_scheme: ColorScheme,
    /// RGB 0..=1, when an accent is set.
    pub accent: Option<(f64, f64, f64)>,
}

/// Events from the portal, marshalled to the reactive thread.
#[derive(Clone, Debug, PartialEq)]
pub enum XdgEvent {
    /// The initial `ReadAll` of the appearance namespace landed.
    Appearance(Appearance),
    /// `SettingChanged(namespace, key, value)`.
    SettingChanged {
        namespace: String,
        key: String,
        value: zbus::zvariant::OwnedValue,
    },
    /// The portal went away; the head degrades to hardcoded light.
    Gone,
}
