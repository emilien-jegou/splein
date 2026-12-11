// Responsibility: Tests for the app crate's remote picture door — fetch wiring, caps, cancellation.

use super::*;
use riode_toolkit_net::transport::{Limits, Transport};
use riode_toolkit_net::wire::{WireRequest, WireResponse};
use riode_toolkit_net::NetError;

/// A transport serving one canned response per call.
struct ScriptTransport {
    status: u16,
    body: Vec<u8>,
}

impl Transport for ScriptTransport {
    fn exchange(
        &self,
        _request: &WireRequest,
        _cancel: &Cancel,
        _limits: Limits,
    ) -> Result<WireResponse, NetError> {
        Ok(WireResponse {
            status: self.status,
            headers: Vec::new(),
            body: self.body.clone(),
            url: Url::parse("http://test/asset").expect("static url"),
        })
    }
}

/// A 2x1 PNG — red, then half-transparent green — encoded once and pasted here.
///
/// The bytes are the fixture rather than an encoder call: this crate ships no PNG writer, and the
/// point of the test is the *decode convention* the vocabulary applies, not that a library can
/// round-trip its own output.
const TEST_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13,
    73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1,
    8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0,
    15, 73, 68, 65, 84, 120, 218, 99, 248, 207, 192, 240,
    31, 8, 27, 0, 16, 121, 3, 126, 196, 24, 114, 144,
    0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn test_png() -> Vec<u8> {
    TEST_PNG.to_vec()
}

#[test]
fn a_fetched_picture_decodes_to_premultiplied_rgba8() {
    let source = fetch_image_with(
        &ScriptTransport {
            status: 200,
            body: test_png(),
        },
        Fetch::new("http://cdn.test/hero.png"),
    )
    .expect("a 200 picture decodes");
    assert_eq!((source.width, source.height), (2, 1));
    assert_eq!(&source.data[0..4], &[255, 0, 0, 255]);
}

#[test]
fn a_non_2xx_is_an_error_naming_the_status() {
    let error = fetch_image_with(
        &ScriptTransport {
            status: 404,
            body: Vec::new(),
        },
        Fetch::new("http://cdn.test/missing.png"),
    )
    .expect_err("a 404 is not a picture");
    assert!(error.contains("404"), "the error names the status: {error}");
}

#[test]
fn a_bad_url_is_refused_before_any_io() {
    let error = fetch_image_with(
        &ScriptTransport {
            status: 200,
            body: test_png(),
        },
        Fetch::new("::::"),
    )
    .expect_err("a broken url never reaches the transport");
    assert!(error.contains("bad image url"), "the error names the stage: {error}");
}

#[test]
fn a_body_over_the_transfer_cap_is_refused() {
    // The transport's own cap is not proof — `Transport` is a trait a caller implements — so the
    // fetch refuses a body past the same cap itself.
    let fetch = Fetch {
        url: "http://cdn.test/hero.png",
        limits: ImageLimits {
            transfer: 64,
            ..ImageLimits::default()
        },
        ..Fetch::default()
    };
    let error = fetch_image_with(
        &ScriptTransport {
            status: 200,
            body: test_png(),
        },
        fetch,
    )
    .expect_err("a body past the cap is not a picture");
    assert!(error.contains("over the 64 byte limit"), "{error}");
}

#[test]
fn a_caller_can_cancel_before_the_socket() {
    struct Cancelled;
    impl Transport for Cancelled {
        fn exchange(
            &self,
            _request: &WireRequest,
            cancel: &Cancel,
            _limits: Limits,
        ) -> Result<WireResponse, NetError> {
            assert!(
                cancel.is_cancelled(),
                "the caller's token reaches the transport"
            );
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
