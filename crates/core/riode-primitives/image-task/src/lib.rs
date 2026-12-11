// Responsibility: The canonical raster-image task spec shared by the registering macro and the baking processor.

//! The task spec shared by the `<img>` macro and the runtime processor.

use maio_core::TaskSpec;
use serde::{Deserialize, Serialize};

/// Rasterize a source image to exactly `width` x `height` RGBA8, premultiplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, maio_macros::TaskSpec)]
#[task(kind = "image:rasterize", version = 1)]
pub struct ImageTask {
    pub width: u32,
    pub height: u32,
}

/// The image processor's registry key.
pub const IMAGE_KIND: &str = <ImageTask as TaskSpec>::KIND;
