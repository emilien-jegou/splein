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
