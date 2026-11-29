// Single responsibility: Wayland layer-shell presentation backend for Aurora.
//
// [`WaylandBackend`] implements [`Backend`](riode::app::runner::Backend) over a `wl_surface` the
// embedder owns, presenting through the engine's swapchain. [`surface_target`] is the whole of the
// platform-specific surface story and [`runner`] the host that drives it. The protocol modules
// ([`background_effect`], [`item_hints`]) are hints *about* that surface — a blur region and a
// packed glass material — so a scene with N glass shapes sends N shapes, not N surfaces.

pub mod background_effect;
pub mod backend;
pub mod handlers;
pub mod host;
pub mod item_hints;
pub mod runner;
pub mod stage;
pub mod surface;
pub mod surface_target;

pub use background_effect::{bind_manager, effect_for_surface, upload_blur_region};
pub use backend::WaylandBackend;
pub use item_hints::{
    bind_item_manager, item_for_surface, upload_item_shape, upload_stage, BackdropNeed,
    RiodeItemManagerV1, RiodeItemV1, Stage,
};
pub use stage::{stages_for, ComposedStage};
pub use runner::{overlay_run, HotConfig, OverlayConfig, SurfacePolicy};
pub use surface::{create_bottom_surface, create_overlay_surface, set_passthrough};
pub use surface_target::wayland_surface_target;
