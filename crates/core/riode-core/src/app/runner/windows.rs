// Responsibility: Delivering platform events to the window they name, and keeping the open set published.

use super::boot::WindowBoot;
use super::console_input::{self, ConsoleInput};
use super::slot::SlotEvent;
use super::imports::{Host, InputEvent, SurfaceId, Waker};
use super::slots::{Route, Slots};
use super::FpsLimit;
use super::Runner;
use crate::app::extension::AppExtension;
use crate::app::window::{OpenWindows, WindowId};
use crate::dev::{console, copy_panic, DevConsole};

/// Everything the loop carries across events that is not a window.
pub(crate) struct Surroundings {
    /// The terminal's key commands, when a console is running.
    console: ConsoleInput,
    /// How much the dev console prints.
    pub(crate) dev_console: DevConsole,
    /// Whether the code-swap loop runs.
    pub(crate) hot_reload: bool,
    /// The budget every window is paced to.
    pub(crate) fps_limit: FpsLimit,
    /// Process-wide extensions.
    pub(crate) extensions: Vec<Box<dyn AppExtension>>,
    /// Opens a window from a declaration.
    pub(crate) boot: WindowBoot,
    /// What the banner reports.
    pub(crate) startup: super::StartupReport,
}

impl Surroundings {
    pub(crate) fn new(runner: Runner, waker: Waker) -> Self {
        let Runner {
            boot,
            extensions,
            fps_limit,
            dev_console,
            hot_reload,
            startup,
        } = runner;
        let console = ConsoleInput::start(waker, dev_console != DevConsole::Off, hot_reload);
        Self {
            console,
            dev_console,
            hot_reload,
            fps_limit,
            extensions,
            boot,
            startup,
        }
    }
}

/// Delivers one platform event to the surface it names, and acts on that surface's verdict.
///
/// One path for both kinds of surface, because a host event names a surface and nothing else: whether
/// it is a window or a popup on one is the loop's answer, and it is the only difference between
/// closing a window and dismissing a menu.
pub(crate) fn route(
    around: &mut Surroundings,
    slots: &mut Slots,
    host: &mut dyn Host,
    surface: SurfaceId,
    event: &InputEvent,
) {
    let Some(route) = slots.route(surface) else {
        return;
    };
    let Some(verdict) = slots
        .slot_mut(route)
        .map(|slot| slot.event(event, &mut around.extensions))
    else {
        return;
    };
    carry_drag(slots, route, host);
    match verdict {
        SlotEvent::Close => match route {
            Route::Window { window, .. } => close(around, slots, host, window),
            Route::Popup(index) => {
                slots.close_popup(index);
            }
        },
        SlotEvent::Present => present(around, slots, host, route),
        SlotEvent::Wants => {
            if let Some(slot) = slots.slot_mut(route) {
                slot.mark_redraw_pending();
            }
        }
        SlotEvent::Quiet => {}
    }
}

/// Hands a drag the view just queued to the platform, or says that the platform has no drag source.
///
/// Between the event and the frame, and inside the same event: a payload is written by a handler
/// during the dispatch above, and the serial a Wayland drag begins at belongs to the press in this
/// very event. A host that answers `false` — a winit window — is told about once, because an app that
/// wired a draggable row needs to know the gesture is not leaving the window here.
fn carry_drag(slots: &mut Slots, route: Route, host: &mut dyn Host) {
    let Some(slot) = slots.slot_mut(route) else {
        return;
    };
    let surface = slot.surface.id();
    let Some(payload) = slot.take_drag_out() else {
        return;
    };
    if !host.drag_out(surface, payload.clone()) {
        tracing::warn!(
            "riode: a drag of {:?} cannot leave this surface — the host has no drag source \
             (see `roadmap/drag-out.md`)",
            payload.mime_types()
        );
    }
}

/// Runs one frame for a surface that asked for one.
///
/// A popup's frame takes no extensions: they are process-wide and describe the window — the frame
/// budget, the hot-reload watcher, the overlay a devtool paints — and a menu is not a second app.
fn present(around: &mut Surroundings, slots: &mut Slots, host: &mut dyn Host, route: Route) {
    match route {
        // The surface that asked, not its declaration's first: a bar repeated over three screens is
        // three layouts, and the one that wants a frame is the one the platform named.
        Route::Window { .. } => {
            if let Some(slot) = slots.slot_mut(route) {
                slot.redraw(&mut around.extensions);
            }
            if around.extensions.iter().any(|ext| ext.should_exit()) {
                host.exit();
            }
        }
        Route::Popup(index) => {
            let mut none: Vec<Box<dyn AppExtension>> = Vec::new();
            if let Some(slot) = slots.slot_mut(Route::Popup(index)) {
                slot.redraw(&mut none);
            }
        }
    }
}

/// Closes one window, leaving the loop when it was the last.
pub(crate) fn close(
    around: &mut Surroundings,
    slots: &mut Slots,
    host: &mut dyn Host,
    id: WindowId,
) {
    if !slots.close(id) {
        return;
    }
    around.boot.windows.note_open(id, false);
    if slots.is_empty() {
        host.exit();
        return;
    }
    publish_open(around, slots);
}

/// Makes the window set a fact every view can read.
///
/// One signal per open window's runtime: a signal belongs to one reactive graph, so the runner writes
/// whichever each window carries. A window that never asked for the set has no signal and is skipped.
pub(crate) fn publish_open(around: &Surroundings, slots: &mut Slots) {
    let open = OpenWindows::new(around.boot.windows.open_keys());
    for slot in slots.window_slots_mut() {
        let signal = slot.engine.runtime().borrow().windows_slot();
        if let Some(signal) = signal {
            signal.set(open.clone());
        }
    }
}

/// Asks every open surface for a frame — every window, then every popup over them.
///
/// A popup is woken with its window because the two share a runtime: a signal written anywhere wakes
/// one callback, and the loop answers it by drawing everything that could have read it.
pub(crate) fn request_all(slots: &mut Slots) {
    for slot in slots.every_slot_mut() {
        slot.request_redraw();
    }
}

/// Drains the terminal's key commands and acts on them.
pub(crate) fn console_commands(around: &mut Surroundings, host: &mut dyn Host) {
    for command in around.console.drain() {
        match command {
            console_input::ConsoleKey::Quit => host.exit(),
            console_input::ConsoleKey::Reload => {
                let handled = around
                    .extensions
                    .iter_mut()
                    .any(|extension| extension.on_console_reload());
                if !handled {
                    console::reload_failed(
                        around.dev_console,
                        "Hot reload is not enabled for this app.",
                    );
                }
            }
            console_input::ConsoleKey::ToggleSummary => console::toggle_summary_mode(),
            console_input::ConsoleKey::CopyPanic => copy_panic::copy(),
        }
    }
}
