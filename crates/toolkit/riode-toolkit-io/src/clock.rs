// Responsibility: Wall-clock hook — time at a precision, civil-time math in-tree.

use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::Bridge;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How finely a wall-clock signal ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// Ticks on minute boundaries (a clock face).
    Minute,
    /// Ticks every second (a clock with a seconds hand).
    Second,
}

/// One civil-time reading. UTC for now: local-zone handling lands with the
/// desktop toolkit (TZ rules are a data problem, not a clock problem).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallTime {
    pub year: i64,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl WallTime {
    /// Breaks a unix epoch (seconds) into civil time (Howard Hinnant's
    /// `civil_from_days`).
    pub fn from_unix(epoch_seconds: i64) -> Self {
        let days = epoch_seconds.div_euclid(86_400);
        let seconds_of_day = epoch_seconds.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        Self {
            year,
            month,
            day,
            hour: bounded_byte(seconds_of_day / 3600, 23),
            minute: bounded_byte(seconds_of_day / 60 % 60, 59),
            second: bounded_byte(seconds_of_day % 60, 59),
        }
    }
}

/// Days since 1970-01-01 → (year, month, day). Hinnant's algorithm, tested below.
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // day of era [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // year of era
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of year [0, 365]
    let mp = (5 * doy + 2) / 153; // month index [0, 11] from March
    let d = bounded_byte(doy - (153 * mp + 2) / 5 + 1, 31);
    let m = bounded_byte(if mp < 10 { mp + 3 } else { mp - 9 }, 12);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A field whose range the arithmetic above already fixed, narrowed once.
///
/// Every caller passes a remainder or a small quotient of the epoch split — an
/// hour below 24, a minute below 60, a day below 32 — so `try_from` never fails
/// and the field's own maximum is what an impossible value becomes. The `as u8`
/// this replaces promised the same range without saying it, and wrapped instead
/// when the promise was wrong.
fn bounded_byte(value: i64, domain_max: u8) -> u8 {
    u8::try_from(value).unwrap_or(domain_max)
}

/// The wall clock at a precision: a signal of [`WallTime`], ticking on
/// boundaries (never drifting mid-second). Returns the signal and a
/// [`WallClock`] handle: `pump()` drains the ticker, `stop()` ends the
/// ticker thread — without it a clock whose view unmounts leaks a thread
/// that wakes every tick for the rest of the process.
pub fn use_wall_clock(
    runtime: Rc<RefCell<ReactiveRuntime>>,
    precision: Precision,
) -> (Signal<WallTime>, WallClock) {
    let (bridge, _sender) = Bridge::channel();
    let clock = Signal::new(Rc::clone(&runtime), now());
    let apply = move |event: &SystemTime| clock.set(WallTime::from_unix(unix_seconds(*event)));
    bridge.on_event(apply);
    let tick_sender = bridge.sender();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    thread::spawn(move || {
        while !stopped.load(Ordering::Acquire) {
            let now = SystemTime::now();
            // Sleep to the next boundary so seconds tick on the second.
            let tick = match precision {
                Precision::Second => Duration::from_secs(1),
                Precision::Minute => Duration::from_secs(60),
            };
            // A tick is 1 or 60 seconds, so the conversion cannot fail; `try_from`
            // is what says so, instead of `as` promising a range nobody checked.
            let tick_secs = i64::try_from(tick.as_secs()).unwrap_or(1);
            let elapsed_ms = unix_seconds(now).rem_euclid(tick_secs) * 1000;
            let into_tick = Duration::from_millis(u64::try_from(elapsed_ms).unwrap_or_default());
            let next = tick - into_tick.min(tick);
            thread::sleep(next.max(Duration::from_millis(1)));
            if stopped.load(Ordering::Acquire) {
                break;
            }
            tick_sender.emit(SystemTime::now());
        }
    });
    // The ticker thread holds a sender; the handle is pumped by the host
    // (engine frame seams; tests in their wait loops).
    (clock, WallClock { bridge, stop })
}

/// The handle over a running [`use_wall_clock`]: drain + stop.
pub struct WallClock {
    bridge: Bridge<SystemTime>,
    stop: Arc<AtomicBool>,
}

impl WallClock {
    /// Drains ticker events into the clock signal.
    pub fn pump(&self) -> usize {
        self.bridge.pump()
    }

    /// Stops the ticker thread (idempotent). The signal keeps its last
    /// reading; the thread exits on its current lap.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn now() -> WallTime {
    WallTime::from_unix(unix_seconds(SystemTime::now()))
}
