// Responsibility: Rasterizing SVG markup into the shared premultiplied RGBA8 image source, under caps.

//! One rasterizer, two doors: [`rasterize`] with the default limits, and [`rasterize_with`] when the
//! caller's own caps apply.
//!
//! The caps are not decoration. Markup is peer input exactly as a PNG body is — an SVG the app did not
//! write can declare `width="40000"` and be a few hundred bytes — so the target size is checked
//! against the limits *before* the pixmap is allocated, rather than after the allocation has already
//! happened.

use riode_core::scene::ImageSource;

/// What one run-time raster may cost.
///
/// The same shape the picture decoder uses ([`riode_primitives::image::ImageLimits`]) with the field
/// that has no meaning here removed: an SVG arrives as text, so there is no transfer to bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SvgLimits {
    /// The largest target area, in pixels: width × height.
    pub max_pixels: u64,
    /// The largest single target dimension, in pixels.
    pub max_dimension: u32,
}

impl Default for SvgLimits {
    fn default() -> Self {
        Self {
            // 16 megapixels. An icon is 24², a hero illustration is 2000², and four bytes a pixel
            // makes this 64 MB — past anything an app draws as one image and far short of what
            // markup could ask for.
            max_pixels: 16 * 1024 * 1024,
            max_dimension: 8192,
        }
    }
}

/// Why markup did not become a raster.
#[derive(Debug, thiserror::Error)]
pub enum SvgError {
    /// The markup is not SVG this rasterizer reads.
    #[error("this is not SVG the rasterizer reads: {0}")]
    Parse(String),
    /// The markup parsed but declares a zero extent, so there is nothing to draw.
    #[error("the SVG declares a zero extent")]
    Empty,
    /// The target size is outside [`SvgLimits`].
    #[error("a {width}x{height} raster is past the limit ({limits:?})")]
    TooLarge {
        /// The requested width in pixels.
        width: u32,
        /// The requested height in pixels.
        height: u32,
        /// The limits it exceeded.
        limits: SvgLimits,
    },
}

/// Rasterizes `markup` into a `width` × `height` raster, under the default [`SvgLimits`].
///
/// The markup is scaled to fill the target exactly — an app that wants its aspect ratio kept states
/// the size it wants and lets the box's `fit="contain"` letterbox it, which is one rule rather than
/// two. Returns an [`ImageSource`] because that is what `<image src=…>` takes.
pub fn rasterize(markup: &str, size: (u32, u32)) -> Result<ImageSource, SvgError> {
    rasterize_with(markup, size, SvgLimits::default())
}

/// [`rasterize`], with the caller's caps.
pub fn rasterize_with(
    markup: &str,
    size: (u32, u32),
    limits: SvgLimits,
) -> Result<ImageSource, SvgError> {
    let (width, height) = size;
    if width == 0 || height == 0 {
        return Err(SvgError::Empty);
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > limits.max_dimension || height > limits.max_dimension || pixels > limits.max_pixels {
        return Err(SvgError::TooLarge {
            width,
            height,
            limits,
        });
    }
    let tree = resvg::usvg::Tree::from_str(markup, &resvg::usvg::Options::default())
        .map_err(|error| SvgError::Parse(error.to_string()))?;
    let source = tree.size();
    if !(source.width() > 0.0 && source.height() > 0.0) {
        return Err(SvgError::Empty);
    }
    let Some(mut pixmap) = tiny_skia::Pixmap::new(width, height) else {
        return Err(SvgError::TooLarge {
            width,
            height,
            limits,
        });
    };
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(
            width as f32 / source.width(),
            height as f32 / source.height(),
        ),
        &mut pixmap.as_mut(),
    );
    // `tiny-skia` and the scene agree on the byte convention — premultiplied RGBA8, sRGB-encoded RGB —
    // so the buffer crosses without a conversion step.
    Ok(ImageSource::from_rgba8(width, height, pixmap.take()))
}

#[cfg(test)]
#[path = "raster_tests.rs"]
mod raster_tests;
