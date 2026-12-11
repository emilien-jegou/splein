// Responsibility: Decoding picture bytes to the shared premultiplied RGBA8 source, under caps.

use std::io::Cursor;

use riode_core::scene::image::ImageSource;

use super::pixels::premultiply_rgba8;

/// What one remote picture may cost.
///
/// A URL is peer input and a picture is compressed data, so the sizes are decided
/// here and not by whatever the response turns out to contain: the transfer cap
/// bounds the bytes, and the two dimension caps bound the decode — which is the one
/// that matters, because a few kilobytes of PNG can claim 40000² and allocate
/// 6.4 GB of RGBA. The *fetch* that fills `transfer` lives one crate up, in the app
/// crate: the vocabulary decodes what it is handed and opens no socket.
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
#[path = "decode_tests.rs"]
mod tests;
