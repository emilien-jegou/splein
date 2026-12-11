// Responsibility: Converts decoded RGBA8 pixels to the shared premultiplied image-source format.

/// Premultiplies the sRGB-encoded RGB channels by each pixel's alpha in place.
pub(crate) fn premultiply_rgba8(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        // Multiply in `u32` so the product cannot overflow a byte, then narrow: the quotient
        // is `0..=255` by construction, which `try_from` states.
        pixel[0] = scale_channel(pixel[0], alpha);
        pixel[1] = scale_channel(pixel[1], alpha);
        pixel[2] = scale_channel(pixel[2], alpha);
    }
}

/// One channel premultiplied by an alpha in `0..=255`.
///
/// The product fits a `u32` and the quotient fits a byte: `try_from` is the statement, and the
/// channel maximum is what an impossible value would become.
fn scale_channel(channel: u8, alpha: u32) -> u8 {
    u8::try_from(u32::from(channel) * alpha / 255).unwrap_or(u8::MAX)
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
