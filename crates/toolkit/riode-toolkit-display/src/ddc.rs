// Responsibility: The DDC/CI backend (feature `ddc`) — external monitor brightness over /dev/i2c.

use ddc_hi::{Ddc, Display};

/// The MCCS VCP brightness feature code (the one universal code).
const BRIGHTNESS: u8 = 0x10;

/// One external monitor reachable over DDC/CI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DdcMonitor {
    /// The backend identity string (ddc-hi's per-backend unique id).
    pub id: String,
    pub model: String,
    /// The VCP brightness value.
    pub brightness: u16,
    pub max_brightness: u16,
}

impl DdcMonitor {
    /// The current brightness fraction 0..1, as reported by the monitor.
    pub fn level(&self) -> f32 {
        if self.max_brightness == 0 {
            return 0.0;
        }
        (self.brightness as f32 / self.max_brightness as f32).clamp(0.0, 1.0)
    }
}

/// Enumerates every DDC-capable monitor and reads its current brightness.
/// Synchronous and slow (I²C round-trips) — run off the reactive thread.
pub fn ddc_monitors() -> Vec<DdcMonitor> {
    Display::enumerate()
        .into_iter()
        .filter_map(|mut display| {
            let value = display.handle.get_vcp_feature(BRIGHTNESS).ok()?;
            Some(DdcMonitor {
                id: display.info.id.clone(),
                model: display.info.model_name.clone().unwrap_or_default(),
                brightness: value.value(),
                max_brightness: value.maximum(),
            })
        })
        .collect()
}

/// Sets one monitor's brightness fraction, matched by [`DdcMonitor::id`].
/// Fire-and-forget on a backend thread (a DDC write is a multi-hundred-
/// millisecond I²C conversation).
pub fn set_ddc_brightness(id: &str, level: f32) {
    let level = level.clamp(0.0, 1.0);
    let id = id.to_string();
    thread::spawn(move || {
        for mut display in Display::enumerate() {
            if display.info.id != id {
                continue;
            }
            let Ok(value) = display.handle.get_vcp_feature(BRIGHTNESS) else {
                return;
            };
            let target = (level * value.maximum() as f32).round() as u16;
            if let Err(error) = display.handle.set_vcp_feature(BRIGHTNESS, target) {
                tracing::warn!(target: "riode::toolkit", "ddc write: {error}");
            }
            return;
        }
        tracing::warn!(target: "riode::toolkit", "display: unknown ddc monitor {id}");
    });
}

use std::thread;
