// Responsibility: Developer-facing debug tooling — the timeline scrubber overlay.
mod imports {
    pub(super) use crate::anim::timeline::TimelineHandle;
    pub(super) use crate::foundation::{
        chain::Chain, color::Color, geometry::{Point, ResolvedRect}, layer_paint::LayerPaint,
    };
    pub(super) use crate::scene::command::SceneCommand;
    #[cfg(test)]
    pub(super) use crate::anim::Transition;
    #[cfg(test)]
    pub(super) use crate::reactive::{Cx, ReactiveRuntime, ambient_guard};
}

pub mod scrubber;

pub use scrubber::{DevScrubber, ScrubberLayout, ScrubberMetrics, TrackView};
