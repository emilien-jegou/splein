// Responsibility: Tests for the remote picture loader — decode convention, fetch wiring, error paths.

use super::*;
use riode_toolkit_net::transport::{Limits, Transport};
use riode_toolkit_net::wire::{Method, WireRequest, WireResponse};

/// A transport serving one canned response per call, then errors.
struct ScriptTransport {
    status: u16,
    body: Vec<u8>,
}

impl Transport for ScriptTransport {
    fn exchange(&self, _request: &WireRequest, _cancel: &Cancel, _limits: Limits) -> Result<WireResponse, riode_toolkit_net::NetError> {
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
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("png encode");
    out
}

#[test]
fn a_fetched_picture_decodes_to_premultiplied_rgba8() {
    let source = fetch_image_with(&ScriptTransport { status: 200, body: test_png() }, "http://cdn.test/hero.png")
        .expect("a 200 picture decodes");
    assert_eq!((source.width, source.height), (2, 1));
    // Red, opaque: premultiply is the identity.
    assert_eq!(&source.data[0..4], &[255, 0, 0, 255]);
    // Green at a=128: RGB channels halve under premultiply.
    assert_eq!(&source.data[4..8], &[0, 128, 0, 128]);
}

#[test]
fn a_non_2xx_is_an_error_naming_the_status() {
    let error = fetch_image_with(&ScriptTransport { status: 404, body: Vec::new() }, "http://cdn.test/missing.png")
        .expect_err("a 404 is not a picture");
    assert!(error.contains("404"), "the error names the status: {error}");
}

#[test]
fn garbage_bytes_decode_to_a_named_error() {
    let error = decode_image(b"not an image at all").expect_err("garbage is not a picture");
    assert!(error.contains("decode failed"), "the error names the stage: {error}");
}

#[test]
fn a_bad_url_is_refused_before_any_io() {
    let error = fetch_image_with(&ScriptTransport { status: 200, body: test_png() }, "::::").expect_err("a broken url never reaches the transport");
    assert!(error.contains("bad image url"), "the error names the stage: {error}");
}
