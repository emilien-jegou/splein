// Responsibility: Backend-agnostic raster image payload and buffer invariants.

use std::sync::Arc;

/// Shared raster payload. `data` is premultiplied RGBA8 with sRGB-encoded RGB channels.
///
/// This byte convention is the scene contract: element loaders produce it, and renderers must not
/// apply the ordinary sRGB transfer decode directly to the already-premultiplied RGB channels.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageSource {
    pub width: u32,
    pub height: u32,
    pub data: Arc<Vec<u8>>,
}

/// Premultiplies the sRGB-encoded RGB channels by each pixel's alpha, in place.
///
/// The scene's convention, and the only conversion a backend owes it. Public because the decoders
/// live outside this crate: a frame arriving from a video decoder is straight-alpha RGBA8, and a
/// renderer handed that would blend it twice.
pub fn premultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        // Multiply in `u32` so the product cannot overflow a byte, then narrow: the quotient is
        // `0..=255` by construction, which `try_from` states.
        pixel[0] = scale_channel(pixel[0], alpha);
        pixel[1] = scale_channel(pixel[1], alpha);
        pixel[2] = scale_channel(pixel[2], alpha);
    }
}

/// One channel premultiplied by an alpha in `0..=255`.
fn scale_channel(channel: u8, alpha: u32) -> u8 {
    u8::try_from(u32::from(channel) * alpha / 255).unwrap_or(u8::MAX)
}

impl ImageSource {
    /// Builds an image source from bytes in the shared premultiplied RGBA8 sRGB convention.
    ///
    /// A buffer whose length does not match its dimensions is a loader bug, not
    /// a reason to abort the frame: it logs and yields a transparent 1×1 image,
    /// which lays out and draws harmlessly. Use [`ImageSource::try_from_rgba8`]
    /// when the caller wants to know.
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, bytes: Vec<u8>) -> Self {
        match Self::try_from_rgba8(width, height, bytes) {
            Some(image) => image,
            None => {
                tracing::error!(
                    "riode: ImageSource {width}x{height} does not match its buffer; \
                     drawing a transparent pixel instead"
                );
                Self::one_pixel()
            }
        }
    }

    /// Builds an image source if the byte length matches its RGBA8 dimensions.
    #[must_use]
    pub fn try_from_rgba8(width: u32, height: u32, bytes: Vec<u8>) -> Option<Self> {
        (rgba_len(width, height) == Some(bytes.len())).then(|| Self {
            width,
            height,
            data: Arc::new(bytes),
        })
    }

    /// Builds an image source from a decoder's **straight-alpha** RGBA8 bytes.
    ///
    /// Every decoder outside this tree — a GIF, a PNG, a video frame from GStreamer — hands back
    /// straight alpha, so the conversion belongs here rather than in each of them: one place applies
    /// it, and a backend that forgot would draw haloes around every translucent pixel. A buffer whose
    /// length does not match its dimensions follows [`Self::from_rgba8`]'s rule.
    #[must_use]
    pub fn from_straight_rgba8(width: u32, height: u32, mut bytes: Vec<u8>) -> Self {
        premultiply_rgba8(&mut bytes);
        Self::from_rgba8(width, height, bytes)
    }

    /// Copies static bytes in the shared premultiplied RGBA8 sRGB convention.
    #[must_use]
    pub fn from_static_rgba8(width: u32, height: u32, bytes: &'static [u8]) -> Self {
        Self::from_rgba8(width, height, bytes.to_vec())
    }

    /// A transparent 1×1 image: the payload every degraded path falls back to.
    #[must_use]
    pub fn empty() -> Self {
        Self::one_pixel()
    }

    /// A fully transparent placeholder of the requested size, for layout
    /// stability while the real bytes load.
    ///
    /// A size that cannot be allocated — dimensions past `usize`, or a
    /// reservation the allocator refuses — degrades to the transparent pixel
    /// with a log, so a placeholder can never take the process down.
    #[must_use]
    pub fn empty_placeholder(width: u32, height: u32) -> Self {
        let (w, h) = (width.max(1), height.max(1));
        let Some(len) = rgba_len(w, h) else {
            tracing::error!("riode: placeholder {w}x{h} exceeds addressable memory; using 1x1");
            return Self::one_pixel();
        };
        let mut data = Vec::new();
        if data.try_reserve_exact(len).is_err() {
            tracing::error!("riode: placeholder {w}x{h} cannot be allocated; using 1x1");
            return Self::one_pixel();
        }
        data.resize(len, 0u8);
        Self {
            width: w,
            height: h,
            data: Arc::new(data),
        }
    }

    #[must_use]
    pub fn aspect_ratio(&self) -> Option<f32> {
        (self.width > 0 && self.height > 0).then(|| self.width as f32 / self.height as f32)
    }

    /// The transparent pixel every degraded path returns. Infallible by
    /// construction: one pixel always fits in memory.
    fn one_pixel() -> Self {
        Self {
            width: 1,
            height: 1,
            data: Arc::new(vec![0u8; 4]),
        }
    }
}

fn rgba_len(width: u32, height: u32) -> Option<usize> {
    usize::try_from(u64::from(width).checked_mul(u64::from(height))?.checked_mul(4)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_source_rejects_a_mismatched_pixel_buffer_without_panicking() {
        assert!(ImageSource::try_from_rgba8(1, 1, vec![0; 3]).is_none());
        assert!(ImageSource::try_from_rgba8(1, 1, vec![0; 4]).is_some());
    }

    #[test]
    fn premultiplication_applies_alpha_to_rgb_and_clears_transparent_color() {
        let mut pixels = [255, 64, 32, 128, 9, 8, 7, 0];

        premultiply_rgba8(&mut pixels);

        assert_eq!(pixels, [128, 32, 16, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn straight_alpha_bytes_become_the_scene_convention() {
        let image = ImageSource::from_straight_rgba8(1, 1, vec![255, 64, 32, 128]);

        assert_eq!(*image.data, vec![128, 32, 16, 128]);
    }

    #[test]
    fn rgba_size_calculation_does_not_wrap_at_u32() {
        assert_eq!(rgba_len(40_000, 40_000), Some(6_400_000_000));
        assert_eq!(rgba_len(u32::MAX, u32::MAX), None);
    }

    #[test]
    fn a_mismatched_buffer_degrades_to_a_transparent_pixel() {
        let image = ImageSource::from_rgba8(4, 4, vec![7; 3]);
        assert_eq!((image.width, image.height), (1, 1));
        assert_eq!(*image.data, vec![0u8; 4]);
    }

    #[test]
    fn an_unaddressable_placeholder_degrades_to_a_transparent_pixel() {
        let image = ImageSource::empty_placeholder(u32::MAX, u32::MAX);
        assert_eq!((image.width, image.height), (1, 1));
        assert_eq!(*image.data, vec![0u8; 4]);
    }
}
