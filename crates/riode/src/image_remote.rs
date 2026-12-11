// Responsibility: Remote pictures — the socket half of `<img src="https://…">`, owned by the app
// crate so the vocabulary can be taken without a network.

//! The vocabulary decodes bytes; it does not fetch them (`riode_primitives::image::decode_image`).
//! That split is deliberate and it is the crates' point: a peer crate that ships its own tags
//! depends on `riode-primitives`, and a vocabulary that can open a socket is a vocabulary that
//! carries a transport, a URL parser and a TLS story into every build of it. So the fetch lives
//! here, behind this crate's `image-remote` feature, and an app that wants network pictures says so
//! once:
//!
//! ```toml
//! riode = { version = "0.2", features = ["image-remote"] }
//! ```
//!
//! The caps are the vocabulary's (`ImageLimits`), because the decode that enforces them is. The
//! transport is `riode-toolkit-net`'s, and it is a seam: `fetch_image_with` takes it, so a caller
//! with pooling, TLS or a test double supplies its own.

use riode_primitives::image::{decode_image, ImageLimits};
use riode_toolkit_common::Cancel;
use riode_toolkit_net::transport::{Limits, TcpTransport, Transport};
use riode_toolkit_net::url::Url;
use riode_toolkit_net::wire::{Method, WireRequest};
use riode_core::scene::image::ImageSource;

/// One fetch: where, how much it may cost, and how to stop it.
///
/// The three travel together because a fetch with a cap but no token, or a token but the wrong cap,
/// is not a thing a caller means to express.
pub struct Fetch<'a> {
    /// The picture's URL.
    pub url: &'a str,
    /// What it may cost — the same caps `decode_image` enforces.
    pub limits: ImageLimits,
    /// The caller's cancellation token: the transport interrupts its own reads with it, so a caller
    /// that wants to abandon the download has what it needs.
    pub cancel: Cancel,
}

impl<'a> Fetch<'a> {
    /// A fetch of `url` under the default limits, with nothing to cancel.
    pub fn new(url: &'a str) -> Self {
        Self {
            url,
            limits: ImageLimits::default(),
            cancel: Cancel::never(),
        }
    }
}

impl Default for Fetch<'_> {
    fn default() -> Self {
        Self::new("")
    }
}

/// Fetches the picture at `url` over the default TCP transport and decodes it.
///
/// Blocking by contract: call it inside `use_async`'s work closure, which runs on a worker thread —
/// the UI thread never waits on the socket.
///
/// ```ignore
/// let img = use_async(move || fetch_image(&url));   // Signal<AsyncValue<ImageSource>>
/// ```
pub fn fetch_image(url: &str) -> Result<ImageSource, String> {
    fetch_image_with(&TcpTransport::new(), Fetch::new(url))
}

/// `fetch_image` against an explicit transport — the seam tests (and a caller with its own pooling
/// or TLS backend) use.
pub fn fetch_image_with<T: Transport>(transport: &T, fetch: Fetch<'_>) -> Result<ImageSource, String> {
    let Fetch { url, limits, cancel } = fetch;
    let parsed = Url::parse(url).map_err(|error| format!("bad image url `{url}`: {error}"))?;
    let request = WireRequest {
        method: Method::Get,
        url: parsed,
        headers: Vec::new(),
        body: None,
    };
    let response = transport
        .exchange(
            &request,
            &cancel,
            Limits {
                max_body: limits.transfer,
                ..Limits::default()
            },
        )
        .map_err(|error| format!("fetch failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("fetch failed: http {}", response.status));
    }
    // The transport's cap is not proof: `Transport` is a trait a caller implements, so a body past
    // the same cap is refused here too.
    if response.body.len() as u64 > limits.transfer {
        return Err(format!(
            "fetch failed: {} bytes is over the {} byte limit",
            response.body.len(),
            limits.transfer
        ));
    }
    decode_image(&response.body, limits)
}

#[cfg(all(test, feature = "image-remote"))]
#[path = "image_remote_tests.rs"]
mod tests;
