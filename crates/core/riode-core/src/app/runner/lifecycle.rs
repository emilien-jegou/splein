// Responsibility: The loop's quiet moments — open the main window, drain requests, decide when to wake.

use std::time::Instant;

use winit::event_loop::{ControlFlow, EventLoopWindowTarget};

use super::boot::BootTiming;
use super::slot::{Pace, WindowSlot};
use super::slots::Slots;
use super::windows::{publish_open, Surroundings};
use crate::app::extension::StartupPhase;
use crate::app::window::{WindowId, WindowRequest};
use crate::dev::console;

/// Opens the main window, reports the boot, and prints the banner.
///
/// Called once, from `Event::NewEvents(StartCause::Init)` — the first moment winit hands out the
/// window target. A second call is a no-op, so the guard is the window set itself.
pub(crate) fn open_primary(
    around: &mut Surroundings,
    slots: &mut Slots,
    target: &EventLoopWindowTarget<()>,
) {
    if !slots.is_empty() {
        return;
    }
    let Some((opened, timing)) = around.boot.open(target, &around.proxy, WindowId::MAIN) else {
        // No window, no app. The same graceful exit a missing display gets, and for the same reason:
        // a one-line cause beats a panic nobody can read.
        eprintln!("riode: the main window could not be created; nothing to show");
        std::process::exit(1);
    };
    slots.insert(WindowSlot::new(opened, around.fps_limit));
    announce(around, slots, timing);
}

/// Reports the boot's phases, then tells the console what the app is.
fn announce(around: &mut Surroundings, slots: &mut Slots, timing: BootTiming) {
    for (phase, elapsed) in [
        (StartupPhase::Window, timing.window),
        (StartupPhase::UiBuild, timing.ui),
        (StartupPhase::Backend, timing.backend),
    ] {
        for extension in &mut around.extensions {
            extension.on_startup_phase(phase, elapsed);
        }
    }
    let (info, phases) = match slots.get_mut(WindowId::MAIN) {
        Some(slot) => (slot.backend.startup_info(), slot.backend.startup_phases()),
        None => return,
    };
    for extension in &mut around.extensions {
        extension.on_backend_startup(&info);
    }
    for timing in phases {
        for extension in &mut around.extensions {
            extension.on_backend_startup_phase(timing);
        }
    }
    console::startup(console::StartupInfo {
        mode: around.dev_console,
        title: &around.startup.title,
        build_engine: around.startup.build_engine,
        backend: &info,
        watching: around.startup.watch_dir.as_deref(),
        hot_reload: around.hot_reload,
        elapsed: around.startup.started.elapsed(),
    });
    publish_open(around, slots);
}

/// Acts on the requests views left during the frame: open, close, then publish what changed.
///
/// Drained in one place, before the loop decides whether to sleep — the same seam a clipboard write
/// crosses, and for the same reason: a view cannot own a native surface, so it asks and the loop does.
fn drain(around: &mut Surroundings, slots: &mut Slots, target: &EventLoopWindowTarget<()>) {
    let requests = around.boot.windows.take_requests();
    let mut changed = false;
    for request in requests {
        match request {
            WindowRequest::Show(id) => {
                if slots.contains(id) {
                    continue;
                }
                match around.boot.open(target, &around.proxy, id) {
                    Some((opened, _)) => {
                        slots.insert(WindowSlot::new(opened, around.fps_limit));
                        changed = true;
                    }
                    None => tracing::warn!(
                        "riode: window {id:?} could not be opened; the request is dropped"
                    ),
                }
            }
            WindowRequest::Hide(id) => {
                changed |= slots.close(id);
                around.boot.windows.note_open(id, false);
            }
        }
    }
    if changed {
        publish_open(around, slots);
    }
    if slots.is_empty() {
        target.exit();
    }
}

/// The loop's quiet moment: act on requests, run any due idle work, then say when to wake up.
pub(crate) fn settle(
    around: &mut Surroundings,
    slots: &mut Slots,
    target: &EventLoopWindowTarget<()>,
) {
    drain(around, slots, target);
    if slots.is_empty() {
        return;
    }
    let now = Instant::now();
    let mut soonest: Option<Instant> = None;
    let mut wants_idle = false;
    for id in slots.ordered() {
        let Some(slot) = slots.get_mut(id) else {
            continue;
        };
        let wake = match slot.pace(now) {
            Pace::Due => None,
            Pace::Wake(at) => Some(at),
            Pace::Idle => {
                wants_idle = true;
                Some(slot.idle_poll(now))
            }
            Pace::Quiet => Some(slot.idle_poll(now)),
        };
        soonest = earliest(soonest, wake);
    }
    // Extensions are process-wide, so idle work is one frame in one window — the main one, or the
    // first still open. Per-window extensions are what would let each window have its own.
    if wants_idle && around.extensions.iter_mut().any(|ext| ext.on_idle()) {
        let first = slots.ordered().first().copied().unwrap_or(WindowId::MAIN);
        if let Some(slot) = slots.get_mut(first) {
            slot.request_redraw();
        }
    }
    match soonest {
        Some(at) => target.set_control_flow(ControlFlow::WaitUntil(at)),
        // Everything that wants a frame has already asked for one, so there is nothing to time.
        None => target.set_control_flow(ControlFlow::Wait),
    }
}

/// The earlier of two optional moments.
fn earliest(current: Option<Instant>, next: Option<Instant>) -> Option<Instant> {
    match (current, next) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}
