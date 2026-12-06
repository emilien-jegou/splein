// Responsibility: Exposes image asset integration for the Riode application facade.

mod loader;
mod pixels;
mod raster;
mod remote;

/// Loads a compiled image artifact, using the development source/JIT fallback when appropriate.
pub use loader::load_asset;

/// Processes Maio image tasks into resized, premultiplied RGBA8 artifacts.
pub use raster::ImageProcessor;

/// Remote pictures: fetch + decode to the shared RGBA8 source (T4.6).
pub use remote::{decode_image, fetch_image, fetch_image_with, Fetch, ImageLimits};
