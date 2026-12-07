// Responsibility: Composition root managing desktop window lifecycle, render surface initialization, and event loops.

pub mod config;
pub mod extension;
pub mod motion;
pub mod painter;
#[cfg(feature = "desktop")]
pub mod run;
pub mod runner;
pub mod telemetry;

pub use config::AppConfig;
pub use extension::{AppExtension, OverlayCaps, StartupPhase};
pub use painter::OverlayPainter;
pub use runner::FpsLimit;

/// What the boot in `run` needs from outside this module, gathered once.
mod imports {
    #[cfg(feature = "desktop")]
    pub(super) use super::config::AppConfig;
    #[cfg(feature = "desktop")]
    pub(super) use super::extension::{AppExtension, StartupPhase};
    #[cfg(feature = "desktop")]
    pub(super) use super::runner::{run_event_loop, Backend};
    #[cfg(feature = "desktop")]
    pub(super) use crate::dev::{console, DevConsole};
    #[cfg(feature = "desktop")]
    pub(super) use crate::dsl::element::IntoElement;
    #[cfg(feature = "desktop")]
    pub(super) use crate::foundation::narrow::{self, Rounding};
    #[cfg(all(feature = "desktop", feature = "hot-reload"))]
    pub(super) use crate::hot_reload::SharedFactory;
    #[cfg(all(feature = "desktop", feature = "hot-reload"))]
    pub(super) use crate::hot_reload::{BuildRunner, CargoRunner, ComponentReloadExtension};
    #[cfg(feature = "desktop")]
    pub(super) use crate::reactive::{Cx, ReactiveRuntime};
    #[cfg(feature = "desktop")]
    pub(super) use crate::runtime::Engine;
    #[cfg(feature = "desktop")]
    pub(super) use std::cell::RefCell;
    #[cfg(feature = "desktop")]
    pub(super) use std::rc::Rc;
    #[cfg(feature = "desktop")]
    pub(super) use std::sync::Arc;
    #[cfg(feature = "desktop")]
    pub(super) use winit::event_loop::EventLoopBuilder;
    #[cfg(feature = "desktop")]
    pub(super) use winit::window::WindowBuilder;
}

pub struct App;

impl App {
    pub fn config() -> AppConfig {
        AppConfig::new()
    }
}
