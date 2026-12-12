// Single responsibility: Winit event loop lifecycle coordination and late-latch frame pacing.

/// Outside dependencies of this folder, gathered for the submodules that may not name them.
mod imports {
    pub(super) use crate::app::extension::AppExtension;
    pub(super) use crate::input::CursorIcon;
    pub(super) use crate::runtime::Engine;
    pub(super) use crate::foundation::narrow::{self, Rounding};
}

pub mod backend;
pub mod clipboard;
#[cfg(feature = "os-clipboard")]
mod clipboard_pixels;
#[cfg(feature = "desktop")]
pub mod cursor;
#[cfg(feature = "desktop")]
mod console_input;
pub mod frame_flow;
pub mod pacing;
#[cfg(feature = "desktop")]
pub mod text_input;
#[cfg(feature = "desktop")]
pub mod pointer;
#[cfg(feature = "desktop")]
pub mod wheel_accel;
#[cfg(feature = "desktop")]
pub mod window_input;

#[cfg(feature = "desktop")]
pub use backend::BackendFactory;
pub use backend::{Backend, BackendStartupInfo, Present, PresentOutcome, PresentReport, SurfaceRequest};
pub use pacing::FpsLimit;

#[cfg(feature = "desktop")]
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(feature = "desktop")]
use winit::event::{Event, WindowEvent};
#[cfg(feature = "desktop")]
use winit::event_loop::{ControlFlow, EventLoop};
#[cfg(feature = "desktop")]
use winit::window::Window;

#[cfg(feature = "desktop")]
use crate::app::extension::AppExtension;
#[cfg(feature = "desktop")]
use crate::input::CursorIcon;
#[cfg(feature = "desktop")]
use crate::runtime::Engine;
#[cfg(feature = "desktop")]
use clipboard::OsClipboardSync;
#[cfg(feature = "desktop")]
use frame_flow::drive_frame;
#[cfg(feature = "desktop")]
use pacing::{compute_jit_wake, compute_target_interval};
#[cfg(feature = "desktop")]
use cursor::sync_cursor_icon;
#[cfg(feature = "desktop")]
use pointer::PointerBridge;
#[cfg(feature = "desktop")]
use text_input::sync_text_input;
#[cfg(feature = "desktop")]
use window_input::{handle_window_input, LoopInputs};
/// The platform cursor for one engine icon.
///
#[cfg(feature = "desktop")]
fn handle_console_commands(
    commands: Vec<console_input::ConsoleKey>,
    elwt: &winit::event_loop::EventLoopWindowTarget<()>,
    extensions: &mut [Box<dyn AppExtension>],
    dev_console: crate::dev::DevConsole,
) {
    for command in commands {
        match command {
            console_input::ConsoleKey::Quit => elwt.exit(),
            console_input::ConsoleKey::Reload => {
                let handled = extensions
                    .iter_mut()
                    .any(|extension| extension.on_console_reload());
                if !handled {
                    crate::dev::console::reload_failed(
                        dev_console,
                        "Hot reload is not enabled for this app.",
                    );
                }
            }
            console_input::ConsoleKey::ToggleSummary => {
                crate::dev::console::toggle_summary_mode();
            }
        }
    }
}

/// Runs the native window event loop, driving frame updates and presentation.
#[cfg(feature = "desktop")]
#[tracing::instrument(skip_all, fields(fps_limit = ?fps_limit))]
#[allow(clippy::too_many_arguments)]
pub fn run_event_loop(
    event_loop: EventLoop<()>,
    window: Arc<Window>,
    mut engine: Engine,
    mut backend: Box<dyn Backend>,
    mut extensions: Vec<Box<dyn AppExtension>>,
    fps_limit: FpsLimit,
    dev_console: crate::dev::DevConsole,
    hot_reload: bool,
) {
    let console_input = console_input::ConsoleInput::start(
        event_loop.create_proxy(),
        dev_console != crate::dev::DevConsole::Off,
        hot_reload,
    );
    let mut pending_resize: Option<(u32, u32)> = None;
    let mut last_activity = Instant::now();
    let mut last_present = Instant::now();
    let mut redraw_pending = true;
    let mut avg_compute = Duration::from_millis(2);
    let mut pointer = PointerBridge::new();
    let mut cursor = CursorIcon::Default;
    // IME permission and the caret area the candidate window follows, both derived per frame.
    let mut ime_allowed = false;
    let mut ime_area: Option<[f32; 4]> = None;
    // Copy-out only: readonly Ctrl+C selections reach the OS clipboard here,
    // in a real window only. Headless engines never construct this path.
    let mut os_clipboard = OsClipboardSync::new();

    let target_interval = compute_target_interval(fps_limit, &window);
    window.request_redraw();

    event_loop
        .run(move |event, elwt| match event {
            Event::WindowEvent {
                event: win_event, ..
            } => {
                last_activity = Instant::now();
                let mut inputs = LoopInputs::new(
                    &mut pointer,
                    &mut engine,
                    &window,
                    &mut os_clipboard,
                    &mut extensions,
                );
                if handle_window_input(&mut inputs, &win_event) {
                    redraw_pending = true;
                }
                cursor = sync_cursor_icon(&window, &engine, cursor);
                match win_event {
                    WindowEvent::CloseRequested => elwt.exit(),
                    WindowEvent::Resized(size) => {
                        pending_resize = Some((size.width.max(1), size.height.max(1)));
                        redraw_pending = true;
                    }
                    WindowEvent::ScaleFactorChanged { .. } => {
                        // Physical size may be unchanged while the ratio moves
                        // (dragging between same-resolution monitors). Recompute
                        // the logical viewport and force a present.
                        let size = window.inner_size();
                        pending_resize = Some((size.width.max(1), size.height.max(1)));
                        redraw_pending = true;
                    }
                    WindowEvent::RedrawRequested => {
                        let frame = drive_frame(
                            &window,
                            &mut engine,
                            &mut *backend,
                            &mut extensions,
                            pending_resize.take(),
                        );
                        if extensions.iter().any(|ext| ext.should_exit()) {
                            elwt.exit();
                        }
                        avg_compute = avg_compute.mul_f32(0.8) + frame.compute.mul_f32(0.2);
                        // Layout may have moved content under the pointer this frame.
                        cursor = sync_cursor_icon(&window, &engine, cursor);
                        (ime_allowed, ime_area) =
                            sync_text_input(&window, &engine, ime_allowed, ime_area);
                        last_present = Instant::now();
                        redraw_pending = frame.wants_redraw || engine.has_active_motion();
                        // Key events dispatched inside this frame may have set
                        // the internal clipboard (Ctrl+C): push on change,
                        // fail-soft when there is no OS clipboard to take it.
                        os_clipboard.sync(&engine);
                    }
                    _ => {}
                }
            }
            Event::UserEvent(()) => {
                last_activity = Instant::now();
                handle_console_commands(console_input.drain(), elwt, &mut extensions, dev_console);
                redraw_pending = true;
            }
            Event::AboutToWait => handle_idle_pacing(
                redraw_pending,
                &window,
                elwt,
                target_interval,
                last_present,
                avg_compute,
                last_activity,
                &mut extensions,
            ),
            Event::Resumed => {
                redraw_pending = true;
                window.request_redraw();
            }
            Event::LoopExiting => {
                crate::dev::console::session_ended();
                // The incident blocks were printed when each failure happened, which may be a
                // scrollback ago; a run that ends silently reads as a clean run.
                if let Some(line) = crate::runtime::incident::summary() {
                    tracing::warn!("{line}");
                }
            }
            _ => {}
        })
        .expect("Event loop execution failed");
}

#[cfg(feature = "desktop")]
#[allow(clippy::too_many_arguments)]
fn handle_idle_pacing(
    pending: bool,
    window: &Window,
    elwt: &winit::event_loop::EventLoopWindowTarget<()>,
    interval: Option<Duration>,
    last_present: Instant,
    avg_compute: Duration,
    last_act: Instant,
    extensions: &mut [Box<dyn AppExtension>],
) {
    if pending {
        if let Some(i) = interval {
            let wake = compute_jit_wake(last_present, i, avg_compute);
            if Instant::now() >= wake {
                window.request_redraw();
            } else {
                elwt.set_control_flow(ControlFlow::WaitUntil(wake));
            }
        } else {
            window.request_redraw();
        }
    } else if last_act.elapsed() >= Duration::from_millis(300) {
        if extensions.iter_mut().any(|e| e.on_idle()) {
            window.request_redraw();
        } else {
            elwt.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(500),
            ));
        }
    } else {
        elwt.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(500),
        ));
    }
}

/// Graceful display-init failure shared by every app entry point.
///
/// A bare `.expect` here once ate a whole verification session in a display-less
/// sandbox behind a one-line message. Name the cause, point at headless
/// verification, and exit non-zero instead of panicking.
#[cfg(feature = "desktop")]
pub fn fail_display_init<T>(err: winit::error::EventLoopError) -> T {
    eprintln!("riode: display init failed ({err})");
    eprintln!(
        "riode: no X11/Wayland display reachable from this environment? \
         Verify headlessly instead: riode selftest --ui <image>."
    );
    std::process::exit(1);
}
