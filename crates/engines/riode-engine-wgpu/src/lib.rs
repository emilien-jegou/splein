mod backend;
mod cache;
mod clip;
mod command;
// The paint contract: pass groups, their composed WGSL, the capture pyramid. It was
// `riode-render-contract`, and it is here because everything it emits is WGSL.
pub mod compose;
mod context;
mod counts;
mod device_limits;
pub(crate) mod formats;
mod glyph;
mod image;
pub(crate) mod layer_geometry;
mod material_pipeline;
mod options;
mod pipeline;
mod renderer;
mod report;
mod surface;
mod texel;
mod text_shadow;

pub use backend::WgpuBackend;
pub use context::WgpuContext;
pub use surface::SurfaceHandles;
pub use options::{Extent, PipelineCache, RenderOptions};
pub use renderer::set_encode_census_enabled;
pub use renderer::{EncodeCensus, FrameVerify, Presenting, ReadbackBuffer, WgpuRenderer};
pub use formats::intermediate_format;
pub use report::{texture_bytes, GpuMemoryReport, GpuMeter};

/// What one frame's execution plan came to.
///
/// The counts a probe or a profiler needs, in the shape the plan recorded them: `nodes` are the
/// draws actually issued, `passes` the authored passes they carry, `groups` the fusion groups per
/// phase in `GroupPhase` order (surface, overlay, composite). Comparing the last two is how a
/// port that split into a draw nothing asked for is caught. `levels_built` and `levels_read` are
/// the same question asked of a capture's chain: a level is a downsample pass, so the difference
/// is what a dead-level pass removes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanCensus {
    pub nodes: u32,
    pub passes: u32,
    pub transient_bytes: u64,
    pub groups: [u32; 3],
    /// Levels of every capture chain the frame built, and how many of them a read reaches. The
    /// difference is what a dead-level pass would stop paying for.
    pub levels_built: u32,
    pub levels_read: u32,
    /// The most transient memory the frame had to have resident at once, against
    /// `transient_bytes`, which is what it allocated. The gap is what an aliasing allocator would
    /// give back.
    pub peak_bytes: u64,
}

impl From<renderer::graph::Census> for PlanCensus {
    fn from(census: renderer::graph::Census) -> Self {
        Self {
            nodes: counts::fitted(census.nodes),
            passes: census.passes,
            transient_bytes: census.bytes,
            groups: census.groups.map(u32::from),
            levels_built: census.levels_built,
            levels_read: census.levels_read,
            peak_bytes: census.peak_bytes,
        }
    }
}

/// What the last frame's passes read outside the region it wrote.
///
/// The two numbers are deliberately separate, because only one of them is a defect:
///
/// - `intermediate_px` counts effect footprint that fell outside what this frame painted into an
///   **intermediate** target. Intermediates are cleared to transparent before they are painted, so
///   those texels were transparent where the pass wanted content. Non-zero means the frame is wrong
///   on screen; a probe asserts it is zero.
/// - `frame_px` counts footprint that fell outside what this frame painted into the **frame
///   target**. That is legal only when the region was unchanged since the last frame, which is
///   `DamagePlan`'s claim and no structural check can confirm it. Non-zero is normal on a partial
///   frame; the `frame_coverage` check that runs at the end of every frame is the instrument that
///   confirms the claim (there is no variable to set — it runs unconditionally).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SourceCoverage {
    pub intermediate_px: f32,
    pub frame_px: f32,
    /// The first footprint that read past an intermediate, for the trace line and for probes that
    /// want somewhere to look.
    pub first_defect: Option<riode_core::foundation::ResolvedRect>,
}

use riode_core::render::BackendError;
use std::sync::Arc;

/// Constructs a raw wgpu presentation backend for a window.
pub fn create_backend(
    surface: Arc<dyn riode_core::app::surface::Surface>,
    width: u32,
    height: u32,
) -> Result<Box<dyn riode_core::app::runner::backend::Backend>, BackendError> {
    create_backend_with(surface, Extent::new(width, height), RenderOptions::from_env())
}

/// The same, with the dials stated instead of taken from the environment.
///
/// This pair is the host boundary (`roadmap/audit.md` M7): a shell that wants `RIODE_SCALE=2` gets
/// it through [`create_backend`], and anything that must *decide* what its frames mean — a probe
/// rendering two arms, an app rendering into two windows — passes its own [`RenderOptions`] here
/// and never touches the process's environment.
pub fn create_backend_with(
    surface: Arc<dyn riode_core::app::surface::Surface>,
    extent: Extent,
    options: RenderOptions,
) -> Result<Box<dyn riode_core::app::runner::backend::Backend>, BackendError> {
    Ok(Box::new(WgpuBackend::with_options(surface, extent, options)?))
}
