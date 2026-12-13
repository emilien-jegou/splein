// Responsibility: Delivering platform events to the window they name, and keeping the open set published.

use winit::event::WindowEvent;
use winit::event_loop::{EventLoopProxy, EventLoopWindowTarget};

use super::boot::WindowBoot;
use super::console_input::{self, ConsoleInput};
use super::slot::SlotEvent;
use super::slots::Slots;
use super::FpsLimit;
use super::Runner;
use crate::app::extension::AppExtension;
use crate::app::window::{OpenWindows, WindowId};
use crate::dev::{console, DevConsole};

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
    /// The loop's wake handle, cloned into every window's runtime.
    pub(crate) proxy: EventLoopProxy<()>,
    /// What the banner reports.
    pub(crate) startup: super::StartupReport,
}

impl Surroundings {
    pub(crate) fn new(runner: Runner, proxy: EventLoopProxy<()>) -> Self {
        let Runner {
            boot,
            extensions,
            fps_limit,
            dev_console,
            hot_reload,
            startup,
        } = runner;
        let console =
            ConsoleInput::start(proxy.clone(), dev_console != DevConsole::Off, hot_reload);
        Self {
            console,
            dev_console,
            hot_reload,
            fps_limit,
            extensions,
            boot,
            proxy,
            startup,
        }
    }
}

/// Delivers one platform event to the window it names, and acts on that window's verdict.
pub(crate) fn route(
    around: &mut Surroundings,
    slots: &mut Slots,
    target: &EventLoopWindowTarget<()>,
    platform: winit::window::WindowId,
    event: &WindowEvent,
) {
    let Some(id) = slots.resolve(platform) else {
        return;
    };
    let Some(verdict) = slots
        .get_mut(id)
        .map(|slot| slot.event(event, &mut around.extensions))
    else {
        return;
    };
    match verdict {
        SlotEvent::Close => close(around, slots, target, id),
        SlotEvent::Present => {
            if let Some(slot) = slots.get_mut(id) {
                slot.redraw(&mut around.extensions);
            }
            if around.extensions.iter().any(|ext| ext.should_exit()) {
                target.exit();
            }
        }
        SlotEvent::Wants => {
            if let Some(slot) = slots.get_mut(id) {
                slot.mark_redraw_pending();
            }
        }
        SlotEvent::Quiet => {}
    }
}

/// Closes one window, leaving the loop when it was the last.
pub(crate) fn close(
    around: &mut Surroundings,
    slots: &mut Slots,
    target: &EventLoopWindowTarget<()>,
    id: WindowId,
) {
    if !slots.close(id) {
        return;
    }
    around.boot.windows.note_open(id, false);
    if slots.is_empty() {
        target.exit();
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
    for id in slots.ordered() {
        let Some(slot) = slots.get_mut(id) else {
            continue;
        };
        let signal = slot.engine.runtime().borrow().windows_slot();
        if let Some(signal) = signal {
            signal.set(open.clone());
        }
    }
}

/// Asks every open window for a frame.
pub(crate) fn request_all(slots: &mut Slots) {
    for id in slots.ordered() {
        if let Some(slot) = slots.get_mut(id) {
            slot.request_redraw();
        }
    }
}

/// Drains the terminal's key commands and acts on them.
pub(crate) fn console_commands(around: &mut Surroundings, target: &EventLoopWindowTarget<()>) {
    for command in around.console.drain() {
        match command {
            console_input::ConsoleKey::Quit => target.exit(),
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
        }
    }
}
