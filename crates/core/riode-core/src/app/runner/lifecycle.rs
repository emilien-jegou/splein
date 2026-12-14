// Responsibility: The loop's quiet moments — open the main window, drain requests, decide when to wake.

use std::time::Instant;

use super::boot::BootTiming;
use super::imports::{Host, NodeId, PopupAsk};
use super::slot::{Pace, WindowSlot};
use super::slots::Slots;
use super::windows::{publish_open, Surroundings};
use crate::app::extension::StartupPhase;
use crate::app::window::{WindowId, WindowRequest};
use crate::dev::console;

/// Opens the main window, reports the boot, and prints the banner.
///
/// Called once, from `Event::NewEvents(StartCause::Init)` — the first moment the host hands out
/// surfaces. A second call is a no-op, so the guard is the window set itself.
pub(crate) fn open_primary(
    around: &mut Surroundings,
    slots: &mut Slots,
    host: &mut dyn Host,
) {
    if !slots.is_empty() {
        return;
    }
    let mut opened = around.boot.open_all(host, WindowId::MAIN).into_iter();
    let Some((first, timing)) = opened.next() else {
        // No window, no app. The same graceful exit a missing display gets, and for the same reason:
        // a one-line cause beats a panic nobody can read.
        eprintln!("riode: the main window could not be created; nothing to show");
        std::process::exit(1);
    };
    slots.insert(WindowSlot::new(first, around.fps_limit));
    // The rest of the declaration's surfaces — one per screen on a host that repeats it.
    for (surface, _) in opened {
        slots.insert(WindowSlot::new(surface, around.fps_limit));
    }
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
fn drain(around: &mut Surroundings, slots: &mut Slots, host: &mut dyn Host) {
    let requests = around.boot.windows.take_requests();
    let mut changed = false;
    for request in requests {
        match request {
            WindowRequest::Show(id) => {
                if slots.contains(id) {
                    continue;
                }
                let opened = around.boot.open_all(host, id);
                if opened.is_empty() {
                    tracing::warn!(
                        "riode: window {id:?} could not be opened; the request is dropped"
                    );
                    continue;
                }
                for (surface, _) in opened {
                    slots.insert(WindowSlot::new(surface, around.fps_limit));
                }
                changed = true;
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
    prune_popups(slots);
    for ask in around.boot.windows.take_popup_requests() {
        open_popup(around, slots, host, ask);
    }
    if slots.is_empty() {
        host.exit();
    }
}

/// Drops every popup whose declaring node is gone.
///
/// This is the wire that makes a menu close when the branch that showed it unmounts: the `<popup>` tag
/// asks once, at the node it reserved, and the node is what the loop can re-find. Nothing here tells
/// the app anything — the app is the thing that removed the branch, so it already knows.
fn prune_popups(slots: &mut Slots) {
    let mut dead = Vec::new();
    for (index, parent, marker) in slots.tied_popups() {
        let holds = slots
            .get_mut(parent)
            .is_some_and(|slot| slot.engine.holds_node(NodeId::unpack(marker)));
        if !holds {
            dead.push(index);
        }
    }
    // Backwards: each removal shifts the ones after it.
    for index in dead.into_iter().rev() {
        slots.close_popup(index);
    }
}

/// Opens one popup a view asked for, or says why it did not.
///
/// The parent must be open: a popup lays its content out in the parent's runtime, so a popup whose
/// window closed in the same pass has nowhere to be built. That is a dropped ask, not a panic — the
/// view that asked is being torn down with its window as this runs.
fn open_popup(
    around: &mut Surroundings,
    slots: &mut Slots,
    host: &mut dyn Host,
    ask: PopupAsk,
) -> bool {
    let parent = ask.request.parent;
    let Some(slot) = slots.get_mut(parent) else {
        tracing::warn!(
            "riode: a popup asked for window {parent:?}, which is not open; the ask is dropped"
        );
        return false;
    };
    let Some(opened) = around.boot.open_popup(host, &slot.engine, &ask) else {
        // A host with no popups leaves `Host::open_popup` at its default. The drawing above it is the
        // caller's job — an overlay inside the parent's rect — so silence is the right answer here.
        tracing::debug!("riode: the host has no popup surfaces; the ask is dropped");
        return false;
    };
    slots.insert_popup(WindowSlot::new(opened, around.fps_limit));
    true
}

/// The loop's quiet moment: act on requests, run any due idle work, then say when to wake up.
pub(crate) fn settle(
    around: &mut Surroundings,
    slots: &mut Slots,
    host: &mut dyn Host,
) {
    drain(around, slots, host);
    if slots.is_empty() {
        return;
    }
    let now = Instant::now();
    let mut soonest: Option<Instant> = None;
    let mut wants_idle = false;
    for route in slots.all_routes() {
        let Some(slot) = slots.slot_mut(route) else {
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
    // Everything that wants a frame has already asked for one when nothing is due, so the host is
    // told to sleep until woken rather than to time itself.
    host.wake_after(soonest);
}

/// The earlier of two optional moments.
fn earliest(current: Option<Instant>, next: Option<Instant>) -> Option<Instant> {
    match (current, next) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}
