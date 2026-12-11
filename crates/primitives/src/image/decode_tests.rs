// Responsibility: Tests for the picture decoder — the byte convention and the refusal paths.

use super::*;
use std::io::Cursor;

/// A 2x1 PNG, red then translucent green, built in-test so the decode path is exercised
/// against a real encoder's output rather than a hand-built buffer.
fn test_png() -> Vec<u8> {
    let mut img = image::RgbaImage::new(2, 1);
    img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
    img.put_pixel(1, 0, image::Rgba([0, 255, 0, 128]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("png encode");
    out
}

#[test]
fn garbage_bytes_decode_to_a_named_error() {
    let error = decode_image(b"not an image at all", ImageLimits::default())
        .expect_err("garbage is not a picture");
    assert!(error.contains("decode failed"), "the error names the stage: {error}");
}

#[test]
fn a_picture_over_the_pixel_cap_is_refused_before_decoding() {
    // The caps are asked of the header, so a picture whose dimensions are past
    // them is refused rather than decoded and then dropped: the message is the
    // refusal, not a decode failure.
    let bytes = test_png();
    for limits in [
        ImageLimits { max_dimension: 1, ..ImageLimits::default() },
        ImageLimits { max_pixels: 1, ..ImageLimits::default() },
    ] {
        let error = decode_image(&bytes, limits).expect_err("past the cap");
        assert!(error.contains("decode refused"), "{error}");
    }
    // And the same picture passes under the defaults.
    assert!(decode_image(&bytes, ImageLimits::default()).is_ok());
}

#[test]
fn a_decoded_picture_is_premultiplied_rgba8() {
    let source = decode_image(&test_png(), ImageLimits::default()).expect("a real png decodes");
    assert_eq!((source.width, source.height), (2, 1));
    // Red, opaque: premultiply is the identity.
    assert_eq!(&source.data[0..4], &[255, 0, 0, 255]);
    // Green at a=128: RGB channels halve under premultiply.
    assert_eq!(&source.data[4..8], &[0, 128, 0, 128]);
}
