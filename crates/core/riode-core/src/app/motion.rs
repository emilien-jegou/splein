// Responsibility: The desktop's animation preference, read once from where the desktop records it.

use std::path::{Path, PathBuf};

/// What the desktop says about animation, before the first frame draws one.
///
/// A *pull*, not a subscription: read once at boot, applied once, and never watched. winit exposes
/// no portable answer, so this reads the files the two Linux desktops that own the setting write:
/// GTK's per-major ini, and KDE's `kdeglobals`. A desktop that records it somewhere else — or not
/// at all — answers `None`, and the app keeps whatever it was configured with.
///
/// The caller decides precedence: this is the *desktop's* answer, so a host that sets the preference
/// itself should do so after asking, and an explicit choice then wins over the platform's.
pub fn platform_reduced_motion() -> Option<bool> {
    reduced_motion_in(&config_home()?)
}

/// The same read against an explicit config root — the testable core.
pub fn reduced_motion_in(config: &Path) -> Option<bool> {
    // GTK keeps one ini per major version under `$XDG_CONFIG_HOME`, and both spell the setting the
    // same way. The newer file answers first: a desktop that upgraded writes a `gtk-4.0` ini and
    // leaves the old one behind, so the stale one must not decide.
    for version in ["gtk-4.0", "gtk-3.0"] {
        let ini = config.join(version).join("settings.ini");
        if let Some(enabled) = ini_value(&ini, "Settings", "gtk-enable-animations") {
            return Some(matches!(enabled.as_str(), "false" | "0" | "no"));
        }
    }
    // KDE states the inverse: a duration factor, where zero is the user asking for no animation.
    if let Some(factor) = ini_value(&config.join("kdeglobals"), "KDE", "AnimationDurationFactor") {
        return factor.trim().parse::<f32>().ok().map(|factor| factor == 0.0);
    }
    None
}

/// One `key = value` from one `[section]` of an ini file, if the file both exists and declares it.
///
/// Deliberately not a general ini parser: this reads one key out of one section of a file another
/// program owns, and a parser that handled escapes and includes would still only be asked that.
fn ini_value(file: &Path, section: &str, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim() == section;
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim() == key {
            return Some(value.trim().to_string());
        }
    }
    None
}

/// Where this desktop keeps its configuration.
///
/// `$XDG_CONFIG_HOME` when it is set to an absolute path (the spec says a relative one is invalid
/// and must be ignored), else `$HOME/.config`.
fn config_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(home);
        if path.is_absolute() {
            return Some(path);
        }
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod motion_tests;
