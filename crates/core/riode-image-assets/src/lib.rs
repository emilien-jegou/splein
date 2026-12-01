// Responsibility: Exposes image asset integration for the Riode application facade.

mod loader;
mod pixels;
mod raster;

/// Loads a compiled image artifact, using the development source/JIT fallback when appropriate.
pub use loader::load_asset;

/// Processes Maio image tasks into resized, premultiplied RGBA8 artifacts.
pub use raster::ImageProcessor;
