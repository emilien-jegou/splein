// Responsibility: Converts decoded RGBA8 pixels to the shared premultiplied image-source format.

/// Premultiplies the sRGB-encoded RGB channels by each pixel's alpha in place.
pub(super) fn premultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        pixel[0] = ((pixel[0] as u32 * alpha) / 255) as u8;
        pixel[1] = ((pixel[1] as u32 * alpha) / 255) as u8;
        pixel[2] = ((pixel[2] as u32 * alpha) / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplication_applies_alpha_to_rgb_and_clears_transparent_color() {
        let mut pixels = [255, 64, 32, 128, 9, 8, 7, 0];

        premultiply_rgba8(&mut pixels);

        assert_eq!(pixels, [128, 32, 16, 128, 0, 0, 0, 0]);
    }
}
