// Single responsibility: Wayland layer-shell presentation backend for Aurora.
//
// [`WaylandBackend`] implements [`Backend`](riode::app::runner::Backend) over a `wl_surface` the
// embedder owns, presenting through the engine's swapchain. [`ForeignSurface`] is the whole of the
// platform-specific surface story and [`runner`] the host that drives it. The protocol hints
// (`bind_manager`/`upload_blur_region` for a blur region, `bind_item_manager`/`upload_stage` for a
// packed glass material) are about that surface, so a scene with N glass shapes sends N shapes, not
// N surfaces.

// Only the host that drives the surface is a module an embedder names: a binary boots through
// `runner::overlay_run` and its config types (`roadmap/audit.md` L2). Everything else is reached
// through the allow-list below — a `pub mod` whose interesting items are `pub(crate)` advertises an
// API that does not exist, and `handlers` exported nothing at all.
mod background_effect;
mod backend;
mod foreign_surface;
mod handlers;
mod host;
mod item_hints;
mod poll;
pub mod runner;
mod stage;
mod surface;

pub use background_effect::{bind_manager, effect_for_surface, upload_blur_region};
pub use backend::WaylandBackend;
pub use foreign_surface::{foreign_surface, ForeignSurface};
pub use item_hints::{
    bind_item_manager, item_for_surface, upload_item_shape, upload_stage, BackdropNeed,
    RiodeItemManagerV1, RiodeItemV1, Stage,
};
pub use stage::{stages_for, ComposedStage};
pub use runner::{overlay_run, HotConfig, OverlayConfig, SurfacePolicy};
pub use surface::{create_bottom_surface, create_overlay_surface, set_passthrough};
