// Responsibility: Developer-facing tooling — the timeline scrubber, the console and the logging setup.
mod imports {
    pub(super) use crate::anim::timeline::TimelineHandle;
    pub(super) use crate::app::runner::BackendStartupInfo;
    pub(super) use crate::foundation::{
        chain::Chain, color::Color, geometry::{Point, ResolvedRect}, layer_paint::LayerPaint,
    };
    pub(super) use crate::runtime::frame_profile;
    pub(super) use crate::scene::command::SceneCommand;
    pub(super) use super::console::DevConsole;
    #[cfg(test)]
    pub(super) use crate::anim::Transition;
    #[cfg(test)]
    pub(super) use crate::reactive::{Cx, ReactiveRuntime, ambient_guard};
}

pub mod console;
/// The console's `y`: a key only a desktop window's terminal can press.
#[cfg(feature = "desktop")]
pub(crate) mod copy_panic;
pub(crate) mod journal;
pub mod logging;
pub mod scrubber;

pub use console::DevConsole;
pub use logging::init_dev_logging;
pub use scrubber::{DevScrubber, ScrubberLayout, ScrubberMetrics, TrackView};
