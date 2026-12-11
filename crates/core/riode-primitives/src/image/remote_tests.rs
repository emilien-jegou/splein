// Responsibility: Tests for the remote picture loader — decode convention, fetch wiring, error paths.

use super::*;
use std::io::Cursor;
use riode_toolkit_net::transport::{Limits, Transport};
use riode_toolkit_net::wire::{WireRequest, WireResponse};
use riode_toolkit_net::NetError;

/// A transport serving one canned response per call, then errors.
struct ScriptTransport {
    status: u16,
    body: Vec<u8>,
}

impl Transport for ScriptTransport {
    fn exchange(&self, _request: &WireRequest, _cancel: &Cancel, _limits: Limits) -> Result<WireResponse, NetError> {
        Ok(WireResponse {
            status: self.status,
            headers: Vec::new(),
            body: self.body.clone(),
            url: Url::parse("http://test/asset").expect("static url"),
        })
    }
}

/// A 2x1 PNG, red then translucent green, built in-test so the decode path
/// is exercised against a real encoder's output.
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
fn a_fetched_picture_decodes_to_premultiplied_rgba8() {
    let source = fetch_image_with(
        &ScriptTransport { status: 200, body: test_png() },
        Fetch::new("http://cdn.test/hero.png"),
    )
    .expect("a 200 picture decodes");
    assert_eq!((source.width, source.height), (2, 1));
    // Red, opaque: premultiply is the identity.
    assert_eq!(&source.data[0..4], &[255, 0, 0, 255]);
    // Green at a=128: RGB channels halve under premultiply.
    assert_eq!(&source.data[4..8], &[0, 128, 0, 128]);
}

#[test]
fn a_non_2xx_is_an_error_naming_the_status() {
    let error = fetch_image_with(
        &ScriptTransport { status: 404, body: Vec::new() },
        Fetch::new("http://cdn.test/missing.png"),
    )
    .expect_err("a 404 is not a picture");
    assert!(error.contains("404"), "the error names the status: {error}");
}

#[test]
fn garbage_bytes_decode_to_a_named_error() {
    let error = decode_image(b"not an image at all", ImageLimits::default())
        .expect_err("garbage is not a picture");
    assert!(error.contains("decode failed"), "the error names the stage: {error}");
}

#[test]
fn a_bad_url_is_refused_before_any_io() {
    let error = fetch_image_with(&ScriptTransport { status: 200, body: test_png() }, Fetch::new("::::"))
        .expect_err("a broken url never reaches the transport");
    assert!(error.contains("bad image url"), "the error names the stage: {error}");
}

#[test]
fn a_body_over_the_byte_cap_is_refused() {
    // The transport's own cap is not proof — `Transport` is a trait a caller
    // implements — so the fetch refuses a body past the same cap itself.
    let fetch = Fetch {
        url: "http://cdn.test/hero.png",
        limits: ImageLimits {
            transfer: 64,
            ..ImageLimits::default()
        },
        ..Fetch::default()
    };
    let error = fetch_image_with(&ScriptTransport { status: 200, body: test_png() }, fetch)
        .expect_err("a body past the cap is not a picture");
    assert!(error.contains("over the 64 byte limit"), "{error}");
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
fn a_caller_can_cancel_before_the_socket() {
    // The token is the caller's now: a cancelled fetch is refused by the
    // transport rather than silently starting a download nobody wants.
    struct Cancelled;
    impl Transport for Cancelled {
        fn exchange(
            &self,
            _request: &WireRequest,
            cancel: &Cancel,
            _limits: Limits,
        ) -> Result<WireResponse, NetError> {
            assert!(cancel.is_cancelled(), "the caller's token reaches the transport");
            Err(NetError::Cancelled)
        }
    }
    let (cancel, canceller) = riode_toolkit_common::cancel::channel();
    canceller.cancel();
    let fetch = Fetch {
        url: "http://cdn.test/hero.png",
        cancel,
        ..Fetch::default()
    };
    let error = fetch_image_with(&Cancelled, fetch).expect_err("cancelled before the socket");
    assert!(error.contains("fetch failed"), "{error}");
}
