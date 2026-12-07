// Responsibility: The display head — backlights and leds as reactive state, brightness verbs.

use crate::sysfs::{Backlight, Led};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{Availability, BridgeSender};
use std::cell::RefCell;
use std::rc::Rc;
use std::thread;

/// Display backend events, marshalled to the reactive thread.
#[derive(Clone, Debug)]
pub enum DisplayEvent {
    /// A fresh sysfs snapshot.
    Sync(Vec<Backlight>, Vec<Led>),
    /// Nothing readable (bare containers); the head degrades.
    Gone,
}

/// The display head: every backlight and tracked LED as reactive state.
#[derive(Clone)]
pub struct Display {
    backlights: Signal<Vec<Backlight>>,
    leds: Signal<Vec<Led>>,
    availability: Availability,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Display {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: tests feed [`DisplayEvent`]s through [`Display::handle`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            _lease: None,
            backlights: Signal::new(Rc::clone(&runtime), Vec::new()),
            leds: Signal::new(Rc::clone(&runtime), Vec::new()),
            availability: Availability::new(runtime),
        }
    }

    /// Every backlight device.
    pub fn backlights(&self) -> Signal<Vec<Backlight>> {
        self.backlights
    }

    /// Every tracked LED (keyboard backlights by default).
    pub fn leds(&self) -> Signal<Vec<Led>> {
        self.leds
    }

    /// Whether the backing source is alive and current.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &DisplayEvent) {
        match event {
            DisplayEvent::Sync(backlights, leds) => {
                self.availability.set_available(true);
                self.backlights.set(backlights.clone());
                self.leds.set(leds.clone());
            }
            DisplayEvent::Gone => {
                self.availability.set_available(false);
                self.backlights.set(Vec::new());
                self.leds.set(Vec::new());
            }
        }
    }
}

/// Sets a backlight's brightness, unprivileged, via logind's
/// `Session.SetBrightness` — the path desktop sessions allow. Falls back to
/// a direct sysfs write (works when the shell runs privileged or a udev
/// rule grants the group). Fire-and-forget: everything, including the
/// sysfs reads, runs on the backend thread.
pub fn set_brightness(device: &str, level: f32) {
    let device = device.to_string();
    let level = level.clamp(0.0, 1.0);
    thread::spawn(move || {
        let Some(max) = read_max("/sys/class/backlight", &device) else {
            tracing::warn!(target: "riode::toolkit", "display: unknown backlight {device}");
            return;
        };
        let value = scale_brightness(level, max);
        if set_via_logind("backlight", &device, value) {
            return;
        }
        set_via_sysfs("backlight", &device, value);
    });
}

/// Sets an LED's brightness by the same route as [`set_brightness`].
pub fn set_led_brightness(device: &str, level: f32) {
    let device = device.to_string();
    let level = level.clamp(0.0, 1.0);
    thread::spawn(move || {
        let Some(max) = read_max("/sys/class/leds", &device) else {
            tracing::warn!(target: "riode::toolkit", "display: unknown led {device}");
            return;
        };
        let value = scale_brightness(level, max);
        if set_via_logind("leds", &device, value) {
            return;
        }
        set_via_sysfs("leds", &device, value);
    });
}

/// A device's max_brightness, read off the caller's thread's behalf (backend
/// thread only — a sysfs read can block on a wedged driver).
fn read_max(class_dir: &str, device: &str) -> Option<u32> {
    std::fs::read_to_string(format!("{class_dir}/{device}/max_brightness"))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
}

/// The level fraction scaled to a device's raw range: clamped, rounded,
/// never past max.
pub fn scale_brightness(level: f32, max: u32) -> u32 {
    scaled(level, max)
}

/// A `0..=1` level as the raw value a device's `brightness` file takes.
///
/// The product is clamped to `max` before the conversion, so a level past one cannot ask for
/// a brightness the device cannot hold.
fn scaled(level: f32, max: u32) -> u32 {
    if !level.is_finite() {
        return 0;
    }
    let clamped = (level.clamp(0.0, 1.0) * max as f32).round().clamp(0.0, max as f32);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=max one line up, so the cast is the rounded level"
    )]
    let raw = clamped as u32;
    raw.min(max)
}

/// logind's `SetBrightness` lives on the caller's session object; resolve
/// it with `GetSessionByPID(0)` (our own pid), then set.
fn set_via_logind(subsystem: &str, device: &str, value: u32) -> bool {
    let set = || -> zbus::Result<()> {
        let conn = zbus::blocking::connection::Connection::system()?;
        let manager = zbus::blocking::Proxy::new_owned(
            conn.clone(),
            "org.freedesktop.login1".to_string(),
            "/org/freedesktop/login1".to_string(),
            "org.freedesktop.login1.Manager".to_string(),
        )?;
        let (session_path,): (zbus::zvariant::OwnedObjectPath,) =
            manager.call("GetSessionByPID", &(0u32,))?;
        let session = zbus::blocking::Proxy::new_owned(
            conn,
            "org.freedesktop.login1".to_string(),
            session_path,
            "org.freedesktop.login1.Session".to_string(),
        )?;
        session.call_noreply(
            "SetBrightness",
            &(subsystem.to_string(), device.to_string(), value),
        )
    };
    match set() {
        Ok(()) => true,
        Err(error) => {
            tracing::debug!(target: "riode::toolkit", "logind SetBrightness: {error}");
            false
        }
    }
}

fn set_via_sysfs(subsystem: &str, device: &str, value: u32) {
    if let Err(error) =
        std::fs::write(format!("/sys/class/{subsystem}/{device}/brightness"), value.to_string())
    {
        tracing::warn!(target: "riode::toolkit", "sysfs brightness write: {error}");
    }
}

/// The sampling loop over the class dirs. Blocks forever: an empty tick is
/// a transient state (drivers load late, sandboxes mount sysfs late), so the
/// loop never exits — a later tick with devices brings the head back.
pub(crate) fn run_backend(
    backlight_dir: std::path::PathBuf,
    led_dir: std::path::PathBuf,
    led_suffix: &str,
    sender: BridgeSender<DisplayEvent>,
) {
    loop {
        let backlights = crate::sysfs::read_backlights(&backlight_dir);
        let leds = crate::sysfs::read_leds(&led_dir, led_suffix);
        if backlights.is_empty() && leds.is_empty() {
            sender.emit(DisplayEvent::Gone);
        } else {
            sender.emit(DisplayEvent::Sync(backlights, leds));
        }
        thread::sleep(crate::POLL_INTERVAL);
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::sysfs::BacklightType;

    #[test]
    fn brightness_scaling_clamps_and_rounds() {
        assert_eq!(scale_brightness(0.0, 1000), 0);
        assert_eq!(scale_brightness(1.0, 1000), 1000);
        assert_eq!(scale_brightness(0.5, 1000), 500);
        assert_eq!(scale_brightness(0.1234, 1000), 123);
        // out-of-range levels clamp, never wrap past max
        assert_eq!(scale_brightness(-0.5, 1000), 0);
        assert_eq!(scale_brightness(2.0, 255), 255);
    }

    #[test]
    fn a_sync_event_populates_and_gone_clears_the_head() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let head = Display::new(Rc::clone(&rt));
        let bl = Backlight {
            name: "intel_backlight".into(),
            kind: BacklightType::Raw,
            brightness: 400,
            max_brightness: 1000,
        };
        head.handle(&DisplayEvent::Sync(vec![bl], Vec::new()));
        assert_eq!(head.backlights().get().len(), 1);
        assert!(head.availability.available().get());
        head.handle(&DisplayEvent::Gone);
        assert!(head.backlights().get().is_empty());
    }

    #[test]
    fn a_device_appearing_late_brings_the_head_back() {
        // the backend loop no longer exits on an empty tick: after Gone, a
        // later tick with devices restores the head (drivers load late)
        let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let head = Display::new(Rc::clone(&rt));
        head.handle(&DisplayEvent::Gone);
        assert!(!head.availability().available().get());
        head.handle(&DisplayEvent::Sync(
            vec![Backlight {
                name: "intel_backlight".into(),
                kind: BacklightType::Raw,
                brightness: 400,
                max_brightness: 1000,
            }],
            Vec::new(),
        ));
        assert!(head.availability().available().get());
        assert_eq!(head.backlights().get().len(), 1);
    }
}
