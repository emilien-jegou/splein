pub mod backend;
pub mod cache;
pub mod clip;
pub mod command;
pub mod context;
pub mod glyph;
pub mod image;
pub(crate) mod layer_geometry;
pub mod material_pipeline;
pub mod pipeline;
pub mod renderer;
pub mod report;

pub use backend::WgpuBackend;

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
