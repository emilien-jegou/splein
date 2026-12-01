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
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, bytes: Vec<u8>) -> Self {
        Self::try_from_rgba8(width, height, bytes).expect("Image buffer size mismatch")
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

    #[must_use]
    pub fn empty() -> Self {
        Self::from_static_rgba8(1, 1, b"\0\0\0\0")
    }

    #[must_use]
    pub fn empty_placeholder(width: u32, height: u32) -> Self {
        let (w, h) = (width.max(1), height.max(1));
        let len = rgba_len(w, h).expect("image dimensions exceed addressable memory");
        Self {
            width: w,
            height: h,
            data: Arc::new(vec![0u8; len]),
        }
    }

    #[must_use]
    pub fn aspect_ratio(&self) -> Option<f32> {
        (self.width > 0 && self.height > 0).then(|| self.width as f32 / self.height as f32)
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
}
