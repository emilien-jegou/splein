// Responsibility: Remote pictures — bytes over the toolkit transport, decoded
// to the shared premultiplied RGBA8 source, ready for `use_async`'s worker.

use riode_core::scene::image::ImageSource;
use riode_toolkit_common::Cancel;
use riode_toolkit_net::transport::{Limits, TcpTransport, Transport};
use riode_toolkit_net::url::Url;
use riode_toolkit_net::wire::{Method, WireRequest};

use crate::pixels::premultiply_rgba8;

/// Fetches the picture at `url` over the default TCP transport and decodes it.
///
/// Blocking by contract: call it inside `use_async`'s work closure, which runs
/// on a worker thread — the UI thread never waits on the socket. The network
/// lives here, in the caller's dependency tree, never in the engine.
///
/// ```ignore
/// let img = use_async(move || fetch_image(&url));   // Signal<AsyncValue<ImageSource>>
/// ```
pub fn fetch_image(url: &str) -> Result<ImageSource, String> {
    fetch_image_with(&TcpTransport, url)
}

/// `fetch_image` against an explicit transport — the seam tests (and a caller
/// with its own pooling or TLS backend) use.
pub fn fetch_image_with<T: Transport>(transport: &T, url: &str) -> Result<ImageSource, String> {
    let parsed = Url::parse(url).map_err(|error| format!("bad image url `{url}`: {error}"))?;
    let request = WireRequest {
        method: Method::Get,
        url: parsed,
        headers: Vec::new(),
        body: None,
    };
    let response = transport
        .exchange(&request, &Cancel::never(), Limits::default())
        .map_err(|error| format!("fetch failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("fetch failed: http {}", response.status));
    }
    decode_image(&response.body)
}

/// Decodes an in-memory picture (PNG, JPEG, ...) to the shared premultiplied
/// RGBA8 source at its native size. The same byte convention the build-time
/// asset pipeline produces, so a remote picture and a baked asset are
/// indistinguishable downstream.
pub fn decode_image(bytes: &[u8]) -> Result<ImageSource, String> {
    let img = image::load_from_memory(bytes).map_err(|error| format!("decode failed: {error}"))?;
    let (width, height) = (img.width(), img.height());
    let mut rgba = img.into_rgba8().into_raw();
    premultiply_rgba8(&mut rgba);
    ImageSource::try_from_rgba8(width, height, rgba)
        .ok_or_else(|| "decode produced a truncated buffer".to_string())
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
