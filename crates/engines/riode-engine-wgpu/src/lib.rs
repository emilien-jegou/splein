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
