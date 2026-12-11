// Responsibility: Remote pictures — bytes over the toolkit transport, decoded
// to the shared premultiplied RGBA8 source, ready for `use_async`'s worker.

use std::io::Cursor;

use riode_core::scene::image::ImageSource;
use riode_toolkit_common::Cancel;
use riode_toolkit_net::transport::{Limits, TcpTransport, Transport};
use riode_toolkit_net::url::Url;
use riode_toolkit_net::wire::{Method, WireRequest};

use super::pixels::premultiply_rgba8;

/// What one remote picture may cost.
///
/// A URL is peer input and a picture is compressed data, so the sizes are
/// decided here and not by whatever the response turns out to contain: the
/// transfer cap bounds the download, and the two dimension caps bound the decode
/// — which is the one that matters, because a few kilobytes of PNG can claim
/// 40000² and allocate 6.4 GB of RGBA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageLimits {
    /// The largest body worth downloading, in bytes.
    pub transfer: u64,
    /// The largest decoded pixel count: width × height.
    pub max_pixels: u64,
    /// The largest single dimension, in pixels.
    pub max_dimension: u32,
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self {
            transfer: 8 * 1024 * 1024,
            // 32 megapixels: four bytes each is 128 MB, past any wallpaper and
            // far short of what a hostile header would ask for.
            max_pixels: 32 * 1024 * 1024,
            max_dimension: 8192,
        }
    }
}

/// One fetch: where, how much it may cost, and how to stop it.
///
/// The three travel together because a fetch with a cap but no token, or a
/// token but the wrong cap, is not a thing a caller means to express.
pub struct Fetch<'a> {
    /// The picture's URL.
    pub url: &'a str,
    /// What it may cost.
    pub limits: ImageLimits,
    /// The caller's cancellation token — the transport interrupts its own reads
    /// with it, so a caller that wants to abandon the download has what it needs.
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
/// Blocking by contract: call it inside `use_async`'s work closure, which runs
/// on a worker thread — the UI thread never waits on the socket. The network
/// lives here, in the caller's dependency tree, never in the engine.
///
/// ```ignore
/// let img = use_async(move || fetch_image(&url));   // Signal<AsyncValue<ImageSource>>
/// ```
pub fn fetch_image(url: &str) -> Result<ImageSource, String> {
    fetch_image_with(&TcpTransport::new(), Fetch::new(url))
}

/// `fetch_image` against an explicit transport — the seam tests (and a caller
/// with its own pooling or TLS backend) use.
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
    // The transport's cap is not proof: `Transport` is a trait a caller
    // implements, so a body past the same cap is refused here too.
    if response.body.len() as u64 > limits.transfer {
        return Err(format!(
            "fetch failed: {} bytes is over the {} byte limit",
            response.body.len(),
            limits.transfer
        ));
    }
    decode_image(&response.body, limits)
}

/// Decodes an in-memory picture (PNG, JPEG, ...) to the shared premultiplied
/// RGBA8 source at its native size, under `limits`.
///
/// The header is read first and the dimensions are checked before any pixel is
/// decoded, so an absurd picture is refused instead of allocated: `decode` is
/// reached only through this function, and this function refuses first. The
/// byte convention is the build-time asset pipeline's, so a remote picture and a
/// baked asset are indistinguishable downstream.
pub fn decode_image(bytes: &[u8], limits: ImageLimits) -> Result<ImageSource, String> {
    let (width, height) = header_dimensions(bytes)?;
    check_dimensions(width, height, limits)?;
    // The decode, through the same reader the header came from — a picture whose
    // header lies is the decoder's problem, not a second unguarded path.
    let img = reader(bytes)?
        .decode()
        .map_err(|error| format!("decode failed: {error}"))?;
    let (width, height) = (img.width(), img.height());
    // Checked again because the decoder is the authority on the real size.
    check_dimensions(width, height, limits)?;
    let mut rgba = img.into_rgba8().into_raw();
    premultiply_rgba8(&mut rgba);
    ImageSource::try_from_rgba8(width, height, rgba)
        .ok_or_else(|| "decode produced a truncated buffer".to_string())
}

/// One reader over `bytes`, with the format guessed from its first bytes.
fn reader(bytes: &[u8]) -> Result<image::ImageReader<Cursor<&[u8]>>, String> {
    image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("decode failed: {error}"))
}

/// The dimensions the header claims, read without decoding any pixel.
fn header_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    reader(bytes)?
        .into_dimensions()
        .map_err(|error| format!("decode failed: {error}"))
}

/// Refuses a picture whose dimensions are past the caps.
fn check_dimensions(width: u32, height: u32, limits: ImageLimits) -> Result<(), String> {
    if width > limits.max_dimension || height > limits.max_dimension {
        return Err(format!(
            "decode refused: {width}x{height} is over the {} pixel dimension limit",
            limits.max_dimension
        ));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > limits.max_pixels {
        return Err(format!(
            "decode refused: {pixels} pixels is over the {} pixel limit",
            limits.max_pixels
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
