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

/// A two-frame GIF, `20 ms` a frame, from the real encoder — so the decode path meets bytes an
/// encoder actually wrote rather than a buffer this file assembled.
fn test_gif(delays_ms: [u32; 2]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
        for (index, delay) in delays_ms.into_iter().enumerate() {
            let colour = if index == 0 { 200 } else { 40 };
            let buffer = image::RgbaImage::from_pixel(2, 2, image::Rgba([colour, 0, 0, 255]));
            let frame = image::Frame::from_parts(
                buffer,
                0,
                0,
                image::Delay::from_numer_denom_ms(delay, 1),
            );
            encoder.encode_frame(frame).expect("gif encode");
        }
    }
    out
}

#[test]
fn an_animated_picture_decodes_to_a_frame_list_with_its_delays() {
    let animation = decode_animation(&test_gif([40, 60]), ImageLimits::default())
        .expect("a real gif decodes");
    assert_eq!(animation.len(), 2);
    assert!(animation.is_animated());
    assert_eq!(animation.frames()[0].delay, Duration::from_millis(40));
    assert_eq!(animation.frames()[1].delay, Duration::from_millis(60));
    // The frames are distinct pictures, and premultiplied like any other source.
    assert_eq!(animation.frames()[0].source.data[0], 200);
    assert_eq!(animation.frames()[1].source.data[0], 40);
}

#[test]
fn a_still_format_arrives_as_a_one_frame_list_rather_than_an_error() {
    let animation =
        decode_animation(&test_png(), ImageLimits::default()).expect("a still is a list of one");
    assert_eq!(animation.len(), 1);
    assert!(
        !animation.is_animated(),
        "one frame is a still, so a player can skip the machine entirely"
    );
}

#[test]
fn the_pixel_cap_is_a_budget_for_the_whole_animation() {
    // Four pixels a frame, two frames: a budget of six cannot hold both.
    let bytes = test_gif([40, 40]);
    let error = decode_animation(
        &bytes,
        ImageLimits {
            max_pixels: 6,
            ..ImageLimits::default()
        },
    )
    .expect_err("past the budget");
    assert!(
        error.contains("pixel budget"),
        "the refusal names the budget rather than one frame: {error}"
    );
    assert!(
        decode_animation(
            &bytes,
            ImageLimits {
                max_pixels: 8,
                ..ImageLimits::default()
            }
        )
        .is_ok(),
        "exactly eight pixels of frames fit"
    );
}
