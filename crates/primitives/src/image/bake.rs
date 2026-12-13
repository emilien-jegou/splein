// Responsibility: In-memory image decoding, Lanczos3/Triangle resampling, and RGBA8 pixel packing.

use image::imageops::FilterType;
use maio_compiler::{ImageArtifact, ProcessorError, TaskProcessor};
use riode_core::scene::image::premultiply_rgba8;
use riode_primitives_image_task::ImageTask;
use maio_core::AssetTask;

/// Compiler task processor for resizing raster images and packing premultiplied RGBA8 pixels.
#[derive(Default, Clone)]
pub struct ImageProcessor;

impl TaskProcessor for ImageProcessor {
    fn process(
        &self,
        task: &AssetTask,
        source_bytes: &[u8],
    ) -> Result<ImageArtifact, ProcessorError> {
        let spec: ImageTask = task
            .to_spec()
            .map_err(|e| ProcessorError::Format(format!("failed to decode ImageTask: {e}")))?;

        let img = image::load_from_memory(source_bytes)
            .map_err(|e| ProcessorError::Execution(format!("decode failed: {e}")))?;

        let filter = if cfg!(debug_assertions) {
            FilterType::Triangle
        } else {
            FilterType::Lanczos3
        };
        let pw = spec.width.max(1);
        let ph = spec.height.max(1);

        let resized = if pw == img.width() && ph == img.height() {
            img
        } else {
            img.resize_exact(pw, ph, filter)
        };

        let mut rgba = resized.into_rgba8();
        premultiply_rgba8(rgba.as_mut());

        Ok(ImageArtifact {
            width: pw,
            height: ph,
            payload: rgba.into_raw(),
        })
    }
}

/// Registers this tag's processors, so a bake runner can compile `<img>` tasks ahead of time.
///
/// The registration used to exist only inside [`load_asset`](super::load_asset)'s JIT fallback, which
/// meant the *build-time* baker had no way to know what an `image:rasterize` task is: every picture
/// was baked on first paint, in the frame, by a background thread. One door, called from both.
pub fn register_processors(registry: &mut maio_compiler::ProcessorRegistry) {
    registry.register(super::IMAGE_KIND, ImageProcessor);
}
