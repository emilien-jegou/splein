// Responsibility: Converting a clipboard picture between straight alpha and the scene's premultiplied pixels.

//! The scene stores premultiplied RGBA8 ([`ImageSource`](crate::scene::image::ImageSource)); every
//! desktop clipboard API speaks straight alpha. Both directions live here, together and tested,
//! because a one-way conversion is the kind of mistake that only shows up as a dark fringe around
//! every partly transparent pixel.

/// Converts premultiplied RGBA8 to straight RGBA8, the form a clipboard accepts.
///
/// A fully transparent pixel has no colour left to recover — premultiplication destroyed it — so it
/// stays zeroed rather than inventing one.
///
/// Rounds to nearest rather than truncating: both directions divide, and truncating twice loses a
/// unit on most semi-transparent pixels, which is a picture that dims every time it is copied.
#[must_use]
pub(crate) fn to_straight(premultiplied: &[u8]) -> Vec<u8> {
    let mut out = premultiplied.to_vec();
    for pixel in out.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            pixel[..3].fill(0);
            continue;
        }
        for channel in &mut pixel[..3] {
            // Round, then clamp: a malformed buffer whose colour exceeds its alpha would otherwise
            // wrap to a dark pixel instead of a bright one.
            let scaled = (u32::from(*channel) * 255 + alpha / 2) / alpha;
            *channel = u8::try_from(scaled.min(255)).unwrap_or(u8::MAX);
        }
    }
    out
}

/// Converts straight RGBA8 to premultiplied RGBA8, the scene's own convention.
#[must_use]
pub(crate) fn to_premultiplied(straight: &[u8]) -> Vec<u8> {
    let mut out = straight.to_vec();
    for pixel in out.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = u8::try_from((u32::from(*channel) * alpha + 127) / 255).unwrap_or(u8::MAX);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_transparent_pixel_survives_a_round_trip() {
        // 128 alpha with the scene's premultiplied 64 becomes 128 straight, and back to 64.
        let premultiplied = [64u8, 32, 16, 128];

        let straight = to_straight(&premultiplied);
        assert_eq!(straight, [128, 64, 32, 128]);

        assert_eq!(to_premultiplied(&straight), premultiplied);
    }

    #[test]
    fn an_opaque_pixel_is_its_own_conversion() {
        let opaque = [9u8, 8, 7, 255];

        assert_eq!(to_straight(&opaque), opaque);
        assert_eq!(to_premultiplied(&opaque), opaque);
    }

    #[test]
    fn a_transparent_pixel_stays_black_because_its_colour_is_already_gone() {
        assert_eq!(to_straight(&[0, 0, 0, 0]), [0, 0, 0, 0]);
        assert_eq!(to_premultiplied(&[255, 255, 255, 0]), [0, 0, 0, 0]);
    }

    #[test]
    fn a_colour_brighter_than_its_alpha_clamps_instead_of_wrapping() {
        // Not producible by premultiplication, but a decoder can hand it over: 255 at alpha 0 would
        // divide by zero and 255 at alpha 1 would overflow a byte.
        assert_eq!(to_straight(&[255, 255, 255, 1]), [255, 255, 255, 1]);
        assert_eq!(to_straight(&[255, 255, 255, 0]), [0, 0, 0, 0]);
    }

    #[test]
    fn a_copy_of_a_translucent_picture_never_darkens_it() {
        // The case rounding exists for: truncating both divisions would return 127 where it was
        // given 128, and a picture would dim a little every time it was copied.
        for alpha in [128u8, 200, 254, 255] {
            let straight = [200u8, 200, 200, alpha];
            let round_trip = to_straight(&to_premultiplied(&straight));
            for (after, before) in round_trip.iter().zip(straight.iter()) {
                assert!(
                    after.abs_diff(*before) <= 1,
                    "alpha {alpha}: {before} came back as {after}"
                );
            }
        }
    }

    #[test]
    fn a_barely_visible_pixel_cannot_keep_its_colour_and_that_is_the_storage_not_the_maths() {
        // Eight-bit premultiplied storage quantises hard at low alpha: a 200 at alpha 1 has one
        // unit to encode it, so it comes back at 255. Stated as the bound it really is, so nobody
        // later "fixes" the conversion chasing an exactness it cannot have.
        for alpha in [1u8, 2, 8, 32] {
            let straight = [200u8, 200, 200, alpha];
            let round_trip = to_straight(&to_premultiplied(&straight));
            let bound = 255u32.div_ceil(u32::from(alpha));
            for (after, before) in round_trip.iter().zip(straight.iter()) {
                assert!(
                    u32::from(after.abs_diff(*before)) <= bound,
                    "alpha {alpha}: {before} came back as {after}, past its {bound} bound"
                );
            }
        }
    }

    #[test]
    fn a_trailing_byte_that_is_not_a_pixel_is_left_alone() {
        // Buffers are whole pixels in practice; a stray byte must not shift the ones before it.
        assert_eq!(to_premultiplied(&[255, 64, 32, 128, 7]), [128, 32, 16, 128, 7]);
    }
}
