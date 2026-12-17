// Responsibility: The loop — who owns it, what it hands the window set, and the one host that runs it.

/// Outside dependencies of this folder, gathered for the submodules that may not name them.
mod imports {
    pub(super) use crate::app::extension::AppExtension;
    pub(super) use crate::input::{ClipboardPayload, CursorIcon, FileDrop};
    #[cfg(feature = "desktop")]
    pub(super) use crate::input::{Composition, DragPayload, GesturePhase, KeyCode, Mods};
    pub(super) use crate::runtime::Engine;
    #[cfg(feature = "desktop")]
    pub(super) use crate::tree::NodeId;
    pub(super) use crate::foundation::narrow::{self, Rounding};
    // The host seam: a child of this folder asks a trait, not an event loop.
    #[cfg(feature = "desktop")]
    pub(super) use crate::app::host::{EventSink, Host, HostEvent, HostLoop, Waker};
    // The input seam: a child of this folder asks the loop's vocabulary, not a windowing system's.
    #[cfg(feature = "desktop")]
    pub(super) use crate::app::input::{Button, InputEvent, WheelDelta};
    #[cfg(feature = "desktop")]
    pub(super) use crate::foundation::Point;
    // The surface seam: a child of this folder asks a trait, not a window.
    #[cfg(feature = "desktop")]
    pub(super) use crate::app::popup::PopupAsk;
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::app::popup::{PopupAnchor, PopupRequest};
    #[cfg(feature = "desktop")]
    pub(super) use crate::app::surface::{Surface, SurfaceId};
    #[cfg(feature = "desktop")]
    pub(super) use crate::app::window::{WindowId, WindowOptions};
    // Test-only: a headless host declares two windows and counts the frames a fake backend takes.
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::app::window::{WindowRequest, Windows};
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::dsl::Element;
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::foundation::Color;
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::render::BackendError;
    #[cfg(feature = "desktop")]
    pub(super) use crate::dev::console;
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::dev::DevConsole;
    #[cfg(feature = "desktop")]
    pub(super) use crate::runtime::incident;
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
#[cfg(feature = "desktop")]
mod terminal;
pub mod frame_flow;
pub mod pacing;
#[cfg(feature = "desktop")]
pub(crate) mod lifecycle;
#[cfg(feature = "desktop")]
pub(crate) mod session;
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
mod winit_host;
#[cfg(feature = "desktop")]
mod winit_input;
#[cfg(feature = "desktop")]
mod winit_surface;

#[cfg(all(test, feature = "desktop"))]
mod fake_host;
#[cfg(all(test, feature = "desktop"))]
mod fake_host_records;
#[cfg(all(test, feature = "desktop"))]
#[path = "deferred_present_tests.rs"]
mod deferred_present_tests;
#[cfg(all(test, feature = "desktop"))]
#[path = "host_fake_tests.rs"]
mod host_fake_tests;
#[cfg(all(test, feature = "desktop"))]
#[path = "popup_fake_tests.rs"]
mod popup_fake_tests;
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
pub use session::Session;
#[cfg(feature = "desktop")]
pub use winit_host::WinitHost;

#[cfg(feature = "desktop")]
use std::path::PathBuf;
#[cfg(feature = "desktop")]
use std::time::Instant;

#[cfg(feature = "desktop")]
use crate::app::extension::AppExtension;
#[cfg(feature = "desktop")]
use crate::dev::DevConsole;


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
