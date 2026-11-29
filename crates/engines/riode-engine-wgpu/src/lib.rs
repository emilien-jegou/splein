mod backend;
mod cache;
mod clip;
mod command;
mod context;
pub(crate) mod formats;
mod glyph;
mod image;
pub(crate) mod layer_geometry;
mod material_pipeline;
mod pipeline;
mod renderer;
mod report;

pub use backend::WgpuBackend;
pub use context::{force_reference_mode, WgpuContext};
pub use renderer::set_encode_census_enabled;
pub use renderer::{EncodeCensus, FrameVerify, ReadbackBuffer, WgpuRenderer};
pub use formats::intermediate_format;
pub use report::{process_gpu_bytes, texture_bytes, GpuMemoryReport};

/// What one frame's execution plan came to.
///
/// The counts a probe or a profiler needs, in the shape the plan recorded them: `nodes` are the
/// draws actually issued, `passes` the authored passes they carry, `groups` the fusion groups per
/// phase in `GroupPhase` order (surface, overlay, composite). Comparing the last two is how a
/// port that split into a draw nothing asked for is caught.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanCensus {
    pub nodes: u32,
    pub passes: u32,
    pub transient_bytes: u64,
    pub groups: [u32; 3],
}

impl From<renderer::graph::Census> for PlanCensus {
    fn from(census: renderer::graph::Census) -> Self {
        Self {
            nodes: census.nodes as u32,
            passes: census.passes,
            transient_bytes: census.bytes,
            groups: census.groups.map(u32::from),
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
///   frame, and `RIODE_VERIFY_FRAMES` is the instrument that confirms the claim.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SourceCoverage {
    pub intermediate_px: f32,
    pub frame_px: f32,
    /// The first footprint that read past an intermediate, for the trace line and for probes that
    /// want somewhere to look.
    pub first_defect: Option<riode::foundation::ResolvedRect>,
}

use riode::render::BackendError;
use std::sync::Arc;

/// Constructs a raw wgpu presentation backend for a window.
pub fn create_backend(
    window: Arc<winit::window::Window>,
    width: u32,
    height: u32,
) -> Result<Box<dyn riode::app::runner::backend::Backend>, BackendError> {
    Ok(Box::new(WgpuBackend::new(window, width, height)?))
}
