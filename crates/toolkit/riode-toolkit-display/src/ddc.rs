// Responsibility: The DDC/CI backend (feature `ddc`) — external monitor brightness over /dev/i2c.

use ddc_hi::{Ddc, Display};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;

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
    let mut bus = I2cBus::default();
    bus.open()
        .into_iter()
        .map(|monitor| DdcMonitor {
            id: monitor.id,
            model: monitor.model,
            brightness: monitor.brightness,
            max_brightness: monitor.max,
        })
        .collect()
}

/// One brightness request on its way to the writer thread.
struct Set {
    id: String,
    level: f32,
}

/// Sets one monitor's brightness fraction, matched by [`DdcMonitor::id`].
///
/// The write itself is a multi-hundred-millisecond I²C conversation, so it
/// happens on one long-lived thread; this only hands it the value. That thread
/// opened the monitors once, when it started, and a burst of requests — a drag
/// is thirty of them — collapses to the last value per monitor. Enumerating the
/// bus per request and spawning a thread per request was the old shape: thirty
/// bus walks and thirty threads for one gesture.
pub fn set_ddc_brightness(id: &str, level: f32) {
    let request = Set {
        id: id.to_string(),
        level: level.clamp(0.0, 1.0),
    };
    if writer().send(request).is_err() {
        // The writer thread is gone (or could not start). A brightness write is
        // best-effort; saying so beats a silently dead control.
        warn_once();
    }
}

/// The writer thread's queue, started on first use.
fn writer() -> &'static Sender<Set> {
    static WRITER: OnceLock<Sender<Set>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("riode-ddc".to_string())
            .spawn(move || serve(&mut I2cBus::default(), &receiver));
        if spawned.is_err() {
            tracing::warn!(
                target: "riode::toolkit",
                "display: cannot start the ddc writer; brightness writes will be dropped"
            );
        }
        sender
    })
}

/// Reports a dead writer once per process, not once per drag step.
fn warn_once() {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        tracing::warn!(
            target: "riode::toolkit",
            "display: the ddc writer is not running; brightness writes are dropped"
        );
    }
}

/// The bus, behind a seam.
///
/// The cost being fixed is *how often* these are called, so a test has to be
/// able to count them; a real monitor cannot be dragged in a unit test.
trait DdcBus {
    /// Opens every monitor for the writer's lifetime. Slow: once.
    fn open(&mut self) -> Vec<OpenMonitor>;
    /// Writes one monitor's absolute value.
    fn write(&mut self, monitor: &OpenMonitor, target: u16);
}

/// A monitor the writer holds open, with the range it writes against.
struct OpenMonitor {
    id: String,
    model: String,
    /// The VCP value read at open time.
    brightness: u16,
    max: u16,
}

/// Drains requests until the queue closes, coalescing each burst.
///
/// Separate from the thread so the policy is testable: one `open`, and one write
/// per monitor per burst — the last value asked for, because a drag's
/// intermediate values are not worth an I²C round-trip each.
fn serve(bus: &mut dyn DdcBus, requests: &Receiver<Set>) {
    let mut opened: Option<Vec<OpenMonitor>> = None;
    while let Ok(first) = requests.recv() {
        let mut wanted = BTreeMap::new();
        wanted.insert(first.id, first.level);
        while let Ok(next) = requests.try_recv() {
            wanted.insert(next.id, next.level);
        }
        let monitors = opened.get_or_insert_with(|| bus.open());
        for (id, level) in wanted {
            let Some(monitor) = monitors.iter().find(|monitor| monitor.id == id) else {
                tracing::warn!(target: "riode::toolkit", "display: unknown ddc monitor {id}");
                continue;
            };
            let target = (level * f32::from(monitor.max)).round() as u16;
            bus.write(monitor, target);
        }
    }
}

/// The real bus: `ddc-hi` over `/dev/i2c-*`.
#[derive(Default)]
struct I2cBus {
    displays: Vec<Display>,
}

impl DdcBus for I2cBus {
    fn open(&mut self) -> Vec<OpenMonitor> {
        self.displays = Display::enumerate();
        self.displays
            .iter_mut()
            .filter_map(|display| {
                let value = display.handle.get_vcp_feature(BRIGHTNESS).ok()?;
                Some(OpenMonitor {
                    id: display.info.id.clone(),
                    model: display.info.model_name.clone().unwrap_or_default(),
                    brightness: value.value(),
                    max: value.maximum(),
                })
            })
            .collect()
    }

    fn write(&mut self, monitor: &OpenMonitor, target: u16) {
        let Some(display) = self
            .displays
            .iter_mut()
            .find(|display| display.info.id == monitor.id)
        else {
            return;
        };
        if let Err(error) = display.handle.set_vcp_feature(BRIGHTNESS, target) {
            tracing::warn!(target: "riode::toolkit", "ddc write: {error}");
        }
    }
}

#[cfg(test)]
#[path = "ddc_tests.rs"]
mod tests;
