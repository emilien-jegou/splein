// Responsibility: Facade of riode-toolkit-display — the use_display hook.

#[cfg(feature = "ddc")]
mod ddc;
mod head;
mod sysfs;

pub use head::{scale_brightness, set_brightness, set_led_brightness, Display, DisplayEvent};
pub use sysfs::{read_backlight, read_backlights, read_led, read_leds, Backlight, BacklightType, Led};

#[cfg(feature = "ddc")]
pub use ddc::{ddc_monitors, set_ddc_brightness, DdcMonitor};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Bridge;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

/// How often sysfs is re-read. sysfs (kernfs) does not deliver inotify
/// events for attribute writes, so polling is the honest watch.
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Which LEDs the hook tracks (name suffix).
pub const LED_SUFFIX: &str = "kbd_backlight";

/// Brightness state as reactive hooks: backlights and keyboard LEDs, live
/// over sysfs. With no devices the head degrades; events feed through
/// [`Display::handle`] only.
pub fn use_display(runtime: Rc<RefCell<ReactiveRuntime>>) -> Display {
    use_display_at(
        runtime,
        PathBuf::from("/sys/class/backlight"),
        PathBuf::from("/sys/class/leds"),
        LED_SUFFIX,
    )
}

/// [`use_display`] with explicit class dirs (tests, sandboxes).
pub fn use_display_at(
    runtime: Rc<RefCell<ReactiveRuntime>>,
    backlight_dir: PathBuf,
    led_dir: PathBuf,
    led_suffix: &str,
) -> Display {
    let display = Display::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::channel();
    let apply = {
        let display = display.clone();
        move |event: &DisplayEvent| display.handle(event)
    };
    bridge.on_event(apply);
    let lease = riode_toolkit_common::Subscription::new(&runtime, Rc::new(move || bridge.pump()));
    let suffix = led_suffix.to_string();
    thread::Builder::new()
        .name("riode-display".into())
        .spawn(move || head::run_backend(backlight_dir, led_dir, &suffix, sender))
        .expect("spawn display backend");
    display.with_lease(lease)
}
