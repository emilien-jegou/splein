// Responsibility: sysfs backlight/led parsing and brightness math.

/// What layer owns the brightness device (the sysfs `type` file).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BacklightType {
    /// Firmware-controlled (ACPI).
    Firmware,
    /// Platform-controlled (EC, vendor drivers).
    Platform,
    /// Raw GPU connector (the common Intel/AMD case).
    #[default]
    Raw,
}

impl BacklightType {
    /// Parses the sysfs device name into a type (`intel_backlight` maps to raw).
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "firmware" => Self::Firmware,
            "platform" => Self::Platform,
            _ => Self::Raw,
        }
    }
}

/// One backlight device as reactive state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backlight {
    /// The sysfs device name ("intel_backlight").
    pub name: String,
    pub kind: BacklightType,
    pub brightness: u32,
    pub max_brightness: u32,
}

impl Backlight {
    /// The brightness fraction 0..1.
    pub fn level(&self) -> f32 {
        if self.max_brightness == 0 {
            return 0.0;
        }
        (self.brightness as f32 / self.max_brightness as f32).clamp(0.0, 1.0)
    }

    /// The logind SetBrightness device path component.
    pub fn logind_subsystem(&self) -> &'static str {
        "backlight"
    }
}

/// One LED device (keyboard backlight and friends) as reactive state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Led {
    pub name: String,
    pub brightness: u32,
    pub max_brightness: u32,
}

impl Led {
    /// The brightness fraction 0..1 against `max_brightness`.
    pub fn level(&self) -> f32 {
        if self.max_brightness == 0 {
            return 0.0;
        }
        (self.brightness as f32 / self.max_brightness as f32).clamp(0.0, 1.0)
    }
}

/// Reads one backlight device directory. `None` when unreadable (device went
/// away mid-read).
pub fn read_backlight(class_dir: &std::path::Path, name: &str) -> Option<Backlight> {
    let dir = class_dir.join(name);
    Some(Backlight {
        name: name.to_string(),
        kind: read_file(&dir, "type")
            .map(|wire| BacklightType::from_wire(wire.trim()))
            .unwrap_or_default(),
        brightness: read_file(&dir, "brightness")?.trim().parse().ok()?,
        max_brightness: read_file(&dir, "max_brightness")?.trim().parse().ok()?,
    })
}

/// Reads one LED device directory.
pub fn read_led(class_dir: &std::path::Path, name: &str) -> Option<Led> {
    let dir = class_dir.join(name);
    Some(Led {
        name: name.to_string(),
        brightness: read_file(&dir, "brightness")?.trim().parse().ok()?,
        max_brightness: read_file(&dir, "max_brightness")?.trim().parse().ok()?,
    })
}

/// Every backlight, sorted by name (stable ordering for renderers).
pub fn read_backlights(class_dir: &std::path::Path) -> Vec<Backlight> {
    let Ok(entries) = std::fs::read_dir(class_dir) else {
        return Vec::new();
    };
    let mut backlights: Vec<Backlight> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| read_backlight(class_dir, &entry.file_name().to_string_lossy()))
        .collect();
    backlights.sort_by(|a, b| a.name.cmp(&b.name));
    backlights
}

/// Every LED whose name ends in `filter_suffix` (e.g. "kbd_backlight").
/// An empty suffix takes all LEDs.
pub fn read_leds(class_dir: &std::path::Path, filter_suffix: &str) -> Vec<Led> {
    let Ok(entries) = std::fs::read_dir(class_dir) else {
        return Vec::new();
    };
    let mut leds: Vec<Led> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| filter_suffix.is_empty() || name.ends_with(filter_suffix))
        .filter_map(|name| read_led(class_dir, &name))
        .collect();
    leds.sort_by(|a, b| a.name.cmp(&b.name));
    leds
}

fn read_file(dir: &std::path::Path, file: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(file)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(backlight: bool) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "riode-display-test-{}-{}",
            backlight,
            std::process::id()
        ));
        let device = if backlight { "intel_backlight" } else { "kbd_backlight" };
        fs::remove_dir_all(&dir).ok();
        let device_dir = dir.join(device);
        fs::create_dir_all(&device_dir).expect("mkdir");
        fs::write(device_dir.join("brightness"), "60000\n").expect("write");
        fs::write(device_dir.join("max_brightness"), "120000\n").expect("write");
        if backlight {
            fs::write(device_dir.join("type"), "raw\n").expect("write");
        }
        dir
    }

    #[test]
    fn a_backlight_device_reads_and_levels() {
        let dir = fixture(true);
        let backlights = read_backlights(&dir);
        assert_eq!(backlights.len(), 1);
        let backlight = &backlights[0];
        assert_eq!(backlight.name, "intel_backlight");
        assert_eq!(backlight.brightness, 60000);
        assert_eq!(backlight.max_brightness, 120000);
        assert_eq!(backlight.kind, BacklightType::Raw);
        assert_eq!(backlight.level(), 0.5);
        assert_eq!(backlight.logind_subsystem(), "backlight");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_led_reads_and_filters_by_suffix() {
        let dir = fixture(false);
        assert_eq!(read_leds(&dir, "kbd_backlight").len(), 1);
        assert_eq!(read_leds(&dir, "nonexistent_suffix").len(), 0);
        assert_eq!(read_leds(&dir, "").len(), 1);
        let led = &read_leds(&dir, "kbd_backlight")[0];
        assert_eq!(led.level(), 0.5);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_class_dir_degrades_to_empty() {
        assert!(read_backlights(std::path::Path::new("/nonexistent")).is_empty());
        assert!(read_leds(std::path::Path::new("/nonexistent"), "").is_empty());
    }

    #[test]
    fn backlight_types_read_the_wire() {
        assert_eq!(BacklightType::from_wire("firmware"), BacklightType::Firmware);
        assert_eq!(BacklightType::from_wire("platform"), BacklightType::Platform);
        assert_eq!(BacklightType::from_wire("raw"), BacklightType::Raw);
        assert_eq!(BacklightType::from_wire("junk"), BacklightType::Raw);
    }
}
