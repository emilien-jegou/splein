// Responsibility: Winit event loop lifecycle — the loop skeleton, and what it hands to the window set.

/// Outside dependencies of this folder, gathered for the submodules that may not name them.
mod imports {
    pub(super) use crate::app::extension::AppExtension;
    pub(super) use crate::input::{ClipboardPayload, CursorIcon, FileDrop};
    pub(super) use crate::runtime::Engine;
    pub(super) use crate::foundation::narrow::{self, Rounding};
    // The surface seam: a child of this folder asks a trait, not a window.
    #[cfg(feature = "desktop")]
    pub(super) use crate::app::surface::{Surface, SurfaceId};
    #[cfg(feature = "desktop")]
    pub(super) use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
    };
    #[cfg(feature = "desktop")]
    pub(super) use winit::window::Window;
}

pub mod backend;
#[cfg(feature = "desktop")]
pub(crate) mod boot;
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
pub(crate) mod lifecycle;
#[cfg(feature = "desktop")]
pub(crate) mod slot;
#[cfg(feature = "desktop")]
pub(crate) mod slots;
#[cfg(feature = "desktop")]
pub mod text_input;
#[cfg(feature = "desktop")]
pub mod pointer;
#[cfg(feature = "desktop")]
pub mod wheel_accel;
#[cfg(feature = "desktop")]
pub mod window_input;
#[cfg(feature = "desktop")]
mod winit_surface;

#[cfg(all(test, feature = "desktop"))]
#[path = "surface_fake_tests.rs"]
mod surface_fake_tests;
#[cfg(feature = "desktop")]
pub(crate) mod windows;

#[cfg(feature = "desktop")]
pub use backend::BackendFactory;
pub use backend::{Backend, BackendStartupInfo, Present, PresentOutcome, PresentReport, SurfaceRequest};
pub use pacing::FpsLimit;

#[cfg(feature = "desktop")]
use std::path::PathBuf;
#[cfg(feature = "desktop")]
use std::time::Instant;

#[cfg(feature = "desktop")]
use crate::app::extension::AppExtension;
#[cfg(feature = "desktop")]
use crate::dev::DevConsole;
#[cfg(feature = "desktop")]
use winit::event::{Event, StartCause};
#[cfg(feature = "desktop")]
use winit::event_loop::EventLoop;

#[cfg(feature = "desktop")]
use lifecycle::{open_primary, settle};
#[cfg(feature = "desktop")]
use slots::Slots;
#[cfg(feature = "desktop")]
use windows::{request_all, route, Surroundings};

/// What the startup banner reports, gathered before the loop because the loop is what can open a window.
#[cfg(feature = "desktop")]
pub(crate) struct StartupReport {
    /// The main window's title, for the banner.
    pub(crate) title: String,
    /// Which builder the hot-reload loop uses, when it runs.
    pub(crate) build_engine: Option<&'static str>,
    /// The directory being watched, when a loop is watching one.
    pub(crate) watch_dir: Option<PathBuf>,
    /// When the process started, so the banner can say how long it took to get here.
    pub(crate) started: Instant,
}

/// Everything the loop drives that is not per window.
#[cfg(feature = "desktop")]
pub(crate) struct Runner {
    /// Opens a window from a declaration, at boot and on request.
    pub(crate) boot: boot::WindowBoot,
    /// Process-wide extensions. Per-window ones are a later item (`roadmap/windows.md`, p3).
    pub(crate) extensions: Vec<Box<dyn AppExtension>>,
    /// The frame budget every window is paced to.
    pub(crate) fps_limit: FpsLimit,
    /// How much the dev console prints.
    pub(crate) dev_console: DevConsole,
    /// Whether the code-swap loop is running.
    pub(crate) hot_reload: bool,
    /// What the banner needs to say.
    pub(crate) startup: StartupReport,
}

/// Runs the platform event loop until the last window closes.
///
/// The windows themselves live in [`Slots`]; this function is the skeleton winit owns — which event
/// belongs to whom — and every decision about a window is one call out of it.
#[cfg(feature = "desktop")]
pub(crate) fn run_event_loop(event_loop: EventLoop<()>, runner: Runner) {
    let proxy = event_loop.create_proxy();
    let mut around = Surroundings::new(runner, proxy);
    let mut slots = Slots::new();
    event_loop
        .run(move |event, elwt| match event {
            // The one moment a window may be created: winit hands the window target here and nowhere
            // else, which is why the main window is opened by the loop rather than before it.
            Event::NewEvents(StartCause::Init) => open_primary(&mut around, &mut slots, elwt),
            Event::WindowEvent { window_id, event } => {
                route(&mut around, &mut slots, elwt, window_id, &event);
            }
            Event::UserEvent(()) => {
                windows::console_commands(&mut around, elwt);
                // A worker, a task or a console command woke the loop without naming a window: the
                // proxy is shared, so which runtime wrote is not knowable here. Drawing every window
                // is the honest answer, and an idle window's frame is a cheap one.
                request_all(&mut slots);
            }
            Event::AboutToWait => settle(&mut around, &mut slots, elwt),
            Event::Resumed => request_all(&mut slots),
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
