// Responsibility: Decoding picture bytes to the shared premultiplied RGBA8 source, under caps.

use std::io::Cursor;
use std::time::Duration;

use riode_core::scene::image::premultiply_rgba8;
use riode_core::scene::image::ImageSource;

use super::animation::{Animation, Frame};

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

/// Decodes an animated picture to a frame list, under `limits`.
///
/// GIF, APNG and animated WebP carry a frame list; every other format arrives as a one-frame
/// [`Animation`] rather than an error, so an app has one door for "whatever is in these bytes" and
/// `<image>` draws the answer either way.
///
/// The pixel cap is a budget for the **whole animation**, not for one frame. A five-hundred-frame
/// file of 400² is eighty megapixels and is refused, which is the shape a hostile file takes: a
/// small header and a great many frames. Nothing is allocated before the first frame's dimensions
/// have been checked, and each later frame is checked against what is left of the budget.
pub fn decode_animation(bytes: &[u8], limits: ImageLimits) -> Result<Animation, String> {
    let format = reader(bytes)?
        .format()
        .ok_or_else(|| "decode failed: unrecognised picture format".to_string())?;
    let mut budget = Budget::new(limits);
    let frames = match format {
        image::ImageFormat::Gif => collect(
            image::codecs::gif::GifDecoder::new(Cursor::new(bytes))
                .map_err(|error| format!("decode failed: {error}"))?,
            &mut budget,
        )?,
        image::ImageFormat::Png => {
            let decoder = image::codecs::png::PngDecoder::new(Cursor::new(bytes))
                .map_err(|error| format!("decode failed: {error}"))?;
            // A plain PNG is not an error here: it is a picture with one frame.
            if !decoder.is_apng().unwrap_or(false) {
                return Ok(Animation::still(decode_image(bytes, limits)?));
            }
            collect(
                decoder
                    .apng()
                    .map_err(|error| format!("decode failed: {error}"))?,
                &mut budget,
            )?
        }
        image::ImageFormat::WebP => collect(
            image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))
                .map_err(|error| format!("decode failed: {error}"))?,
            &mut budget,
        )?,
        _ => return Ok(Animation::still(decode_image(bytes, limits)?)),
    };
    if frames.is_empty() {
        return Err("decode produced no frame".to_string());
    }
    Ok(Animation::new(frames))
}

/// Every frame of `decoder`, premultiplied and charged against `budget`.
fn collect<'a, D: image::AnimationDecoder<'a>>(
    decoder: D,
    budget: &mut Budget,
) -> Result<Vec<Frame>, String> {
    let mut frames = Vec::new();
    for entry in decoder.into_frames() {
        let frame = entry.map_err(|error| format!("decode failed: {error}"))?;
        let delay = delay_of(frame.delay());
        let buffer = frame.into_buffer();
        let (width, height) = (buffer.width(), buffer.height());
        budget.spend(width, height)?;
        let mut rgba = buffer.into_raw();
        premultiply_rgba8(&mut rgba);
        let source = ImageSource::try_from_rgba8(width, height, rgba)
            .ok_or_else(|| "decode produced a truncated frame".to_string())?;
        frames.push(Frame::new(source, delay));
    }
    Ok(frames)
}

/// A frame's delay, as a duration. The ratio is milliseconds over a denominator, so the conversion
/// is a division rather than a rounding — a 3/100 s frame is 30 ms, not 0.
fn delay_of(delay: image::Delay) -> Duration {
    let (numer, denom) = delay.numer_denom_ms();
    duration_from_ms(numer, denom)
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

/// What an animation may cost, spent frame by frame.
struct Budget {
    limits: ImageLimits,
    spent: u64,
}

impl Budget {
    fn new(limits: ImageLimits) -> Self {
        Self { limits, spent: 0 }
    }

    /// Charges one frame: the per-frame dimension caps, then what is left of the budget.
    fn spend(&mut self, width: u32, height: u32) -> Result<(), String> {
        check_dimensions(width, height, self.limits)?;
        self.spent += u64::from(width) * u64::from(height);
        if self.spent > self.limits.max_pixels {
            return Err(format!(
                "decode refused: the animation exceeds the {} pixel budget",
                self.limits.max_pixels
            ));
        }
        Ok(())
    }
}

/// Milliseconds as a duration, dividing rather than rounding.
fn duration_from_ms(numer: u32, denom: u32) -> Duration {
    let denom = u64::from(denom.max(1));
    Duration::from_micros(u64::from(numer) * 1000 / denom)
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
