// Responsibility: Composition root managing desktop window lifecycle, render surface initialization, and event loops.

pub mod config;
pub mod extension;
#[cfg(feature = "desktop")]
pub mod host;
#[cfg(feature = "desktop")]
pub mod input;
pub mod motion;
pub mod open_windows;
pub mod painter;
pub mod popup;
#[cfg(feature = "desktop")]
pub mod run;
pub mod runner;
pub mod surface;
pub mod telemetry;
pub mod window;

pub use config::AppConfig;
pub use extension::{AppExtension, OverlayCaps, StartupPhase};
#[cfg(feature = "desktop")]
pub use host::{EventSink, Host, HostEvent, HostLoop, Waker};
#[cfg(feature = "desktop")]
pub use input::{Button, InputEvent, WheelDelta};
pub use popup::{PopupAnchor, PopupAsk, PopupRequest, PopupSide};
pub use painter::OverlayPainter;
pub use runner::FpsLimit;
pub use surface::{Surface, SurfaceId};
pub use open_windows::OpenWindows;
pub use window::{WindowHandle, WindowIcon, WindowId, WindowOptions, WindowRequest, Windows};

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
    pub(super) use super::input::InputEvent;
    #[cfg(feature = "desktop")]
    pub(super) use super::popup::PopupRequest;
    #[cfg(feature = "desktop")]
    pub(super) use super::runner::{Session, WinitHost};
    #[cfg(feature = "desktop")]
    pub(super) use super::surface::{Surface, SurfaceId};
    #[cfg(feature = "desktop")]
    pub(super) use super::window::{WindowId, WindowOptions};
    #[cfg(feature = "desktop")]
    pub(super) use crate::dev::DevConsole;
    // A popup is asked for from a view, and a test of that ask needs the pieces a view holds.
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::dsl::element::Element;
    #[cfg(all(test, feature = "desktop"))]
    pub(super) use crate::reactive::{ReactiveRuntime, Signal};
    #[cfg(feature = "desktop")]
    pub(super) use crate::dsl::element::IntoElement;
    #[cfg(all(feature = "desktop", feature = "hot-reload"))]
    pub(super) use crate::hot_reload::{BuildRunner, CargoRunner, ComponentReloadExtension};
    #[cfg(feature = "desktop")]
    pub(super) use std::rc::Rc;
    #[cfg(feature = "desktop")]
    pub(super) use crate::foundation::Point;
    #[cfg(feature = "desktop")]
    pub(super) use crate::input::{Composition, DragPayload, GesturePhase, KeyCode, Mods, PointerButton};
    #[cfg(feature = "desktop")]
    pub(super) use std::path::PathBuf;
    #[cfg(feature = "desktop")]
    pub(super) use std::sync::Arc;
    #[cfg(feature = "desktop")]
    pub(super) use std::time::Instant;
}

pub struct App;

impl App {
    pub fn config() -> AppConfig {
        AppConfig::new()
    }
}
