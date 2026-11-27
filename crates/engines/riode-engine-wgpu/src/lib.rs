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
pub use context::WgpuContext;
pub use renderer::{ReadbackBuffer, WgpuRenderer};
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
