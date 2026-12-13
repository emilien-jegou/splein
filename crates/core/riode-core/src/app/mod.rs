// Responsibility: Composition root managing desktop window lifecycle, render surface initialization, and event loops.

pub mod config;
pub mod extension;
#[cfg(feature = "desktop")]
pub mod host;
pub mod motion;
pub mod painter;
#[cfg(feature = "desktop")]
pub mod run;
pub mod runner;
pub mod surface;
pub mod telemetry;
pub mod window;

pub use config::AppConfig;
pub use extension::{AppExtension, OverlayCaps, StartupPhase};
#[cfg(feature = "desktop")]
pub use host::{Host, HostEvent, HostLoop, Waker};
pub use painter::OverlayPainter;
pub use runner::FpsLimit;
pub use surface::{Surface, SurfaceId};
pub use window::{OpenWindows, WindowHandle, WindowId, WindowOptions, WindowRequest, Windows};

/// What the boot in `run` needs from outside this module, gathered once.
mod imports {
    pub(super) use crate::input::CursorIcon;
    pub(super) use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
    #[cfg(feature = "desktop")]
    pub(super) use super::config::AppConfig;
    #[cfg(feature = "desktop")]
    pub(super) use super::extension::{AppExtension, StartupPhase};
    #[cfg(feature = "desktop")]
    pub(super) use super::host::HostLoop;
    #[cfg(feature = "desktop")]
    pub(super) use super::runner::{Session, WinitHost};
    #[cfg(feature = "desktop")]
    pub(super) use super::surface::{Surface, SurfaceId};
    #[cfg(feature = "desktop")]
    pub(super) use super::window::WindowOptions;
    #[cfg(feature = "desktop")]
    pub(super) use crate::dev::DevConsole;
    #[cfg(feature = "desktop")]
    pub(super) use crate::dsl::element::IntoElement;
    #[cfg(all(feature = "desktop", feature = "hot-reload"))]
    pub(super) use crate::hot_reload::{BuildRunner, CargoRunner, ComponentReloadExtension};
    #[cfg(feature = "desktop")]
    pub(super) use std::rc::Rc;
    #[cfg(feature = "desktop")]
    pub(super) use std::sync::Arc;
    #[cfg(feature = "desktop")]
    pub(super) use std::time::Instant;
    #[cfg(feature = "desktop")]
    pub(super) use winit::event::WindowEvent;
}

pub struct App;

impl App {
    pub fn config() -> AppConfig {
        AppConfig::new()
    }
}
