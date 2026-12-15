// Responsibility: The median-cut quantizer — quickshell's ColorQuantizer algorithm.

/// An RGB color, 8 bits per channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// `#rrggbb`, for CSS and logs.
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// The biggest channel spread of a pixel set — the axis the next split cuts.
/// Ties prefer red, then green (quickshell's rule).
fn biggest_range(pixels: &[Rgb]) -> usize {
    let mut min = [255u8; 3];
    let mut max = [0u8; 3];
    for pixel in pixels {
        for channel in 0..3 {
            let value = [pixel.r, pixel.g, pixel.b][channel];
            min[channel] = min[channel].min(value);
            max[channel] = max[channel].max(value);
        }
    }
    let ranges = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    let mut best = 0usize;
    if ranges[1] > ranges[best] {
        best = 1;
    }
    if ranges[2] > ranges[best] {
        best = 2;
    }
    best
}

/// The average of a pixel set — the color a leaf box collapses to.
fn average(pixels: &[Rgb]) -> Option<Rgb> {
    if pixels.is_empty() {
        return None;
    }
    let mut total = [0u64; 3];
    for pixel in pixels {
        total[0] += pixel.r as u64;
        total[1] += pixel.g as u64;
        total[2] += pixel.b as u64;
    }
    let n = u64::try_from(pixels.len()).unwrap_or(u64::MAX);
    Some(Rgb {
        r: channel_average(total[0], n),
        g: channel_average(total[1], n),
        b: channel_average(total[2], n),
    })
}

/// The average of one channel, rounded, back in a channel's own range.
///
/// An average of bytes is a byte, so `try_from` never fails; the channel maximum
/// is the fallback rather than a wrapped `as`. Rounding by adding `n / 2` is what
/// keeps the mean from drifting a shade down on every collapse.
fn channel_average(total: u64, count: u64) -> u8 {
    let mean = total.saturating_add(count / 2) / count.max(1);
    u8::try_from(mean).unwrap_or(u8::MAX)
}

/// Median-cut: recursively split the pixel set on its widest channel at the
/// median, `depth` levels deep; each leaf averages to one color. Depth `d`
/// yields at most `2^d` colors (fewer when a box is empty or uniform).
pub fn median_cut(pixels: &[Rgb], depth: u8) -> Vec<Rgb> {
    if pixels.is_empty() {
        return Vec::new();
    }
    if depth == 0 {
        return average(pixels).into_iter().collect();
    }
    let axis = biggest_range(pixels);
    let mut sorted: Vec<Rgb> = pixels.to_vec();
    let key = |p: &Rgb| [p.r, p.g, p.b][axis];
    sorted.sort_by_key(key);
    let mid = sorted.len() / 2;
    let mut result = median_cut(&sorted[..mid], depth - 1);
    result.extend(median_cut(&sorted[mid..], depth - 1));
    result
}

/// Nearest-neighbor rescale to fit `rescale` on the longest side (quickshell's
/// `KeepAspectRatio` rescale), returning the sampled pixels. A `rescale` of 0
/// means no rescale. Alpha is the caller's concern (fully transparent pixels
/// are dropped before this point).
#[bon::builder]
pub fn rescale<T: Copy>(
    pixels: &[T],
    width: u32,
    height: u32,
    rescale: u32,
) -> (Vec<T>, u32, u32) {
    if width == 0 || height == 0 {
        return (Vec::new(), 0, 0);
    }
    if rescale == 0 || (width <= rescale && height <= rescale) {
        return (pixels.to_vec(), width, height);
    }
    let scale = f64::from(rescale) / f64::from(width.max(height));
    let new_w = scaled_side(width, scale);
    let new_h = scaled_side(height, scale);
    let mut sampled = Vec::with_capacity(sampled_len(new_w, new_h, pixels.len()));
    for y in 0..new_h {
        let src_y = source_coordinate(y, height, new_h);
        for x in 0..new_w {
            let src_x = source_coordinate(x, width, new_w);
            let index = u64::from(src_y) * u64::from(width) + u64::from(src_x);
            if let Some(pixel) = usize::try_from(index).ok().and_then(|at| pixels.get(at)) {
                sampled.push(*pixel);
            }
        }
    }
    (sampled, new_w, new_h)
}

/// A side scaled by `scale`, rounded to a whole pixel and never below one.
///
/// `f64` has no fallible conversion into an integer, so the value is clamped to
/// the target's range first and the one narrowing cast in this file is here: a
/// scaled side cannot be negative and cannot exceed `u32::MAX`, and `NaN` — which
/// no caller produces, `rescale == 0` returning early — lands on one pixel.
fn scaled_side(side: u32, scale: f64) -> u32 {
    let scaled = (f64::from(side) * scale).round();
    if !scaled.is_finite() {
        return 1;
    }
    let clamped = scaled.clamp(0.0, f64::from(u32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=u32::MAX one line up, so the cast is a floor"
    )]
    let whole = clamped as u32;
    whole.max(1)
}

/// The source coordinate a target coordinate samples.
///
/// The target grid is stretched over the source, and the product cannot leave the
/// source, so the narrowing is total; a target coordinate past the source's end
/// samples the last pixel rather than wrapping to the first.
fn source_coordinate(target: u32, source: u32, target_len: u32) -> u32 {
    let sampled = u64::from(target) * u64::from(source) / u64::from(target_len.max(1));
    u32::try_from(sampled).unwrap_or(source.saturating_sub(1))
}

/// How much the sample buffer will hold, or the pixel count when the product does
/// not fit a `usize` — the buffer then grows instead of reserving.
fn sampled_len(width: u32, height: u32, pixels: usize) -> usize {
    u64::from(width)
        .saturating_mul(u64::from(height))
        .try_into()
        .unwrap_or(pixels)
}

#[cfg(test)]
mod quantize_tests {
    use super::*;

    fn pixel(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    #[test]
    fn a_uniform_set_collapses_to_its_average() {
        let pixels = vec![pixel(10, 20, 30); 8];
        let palette = median_cut(&pixels, 2);
        assert_eq!(palette.len(), 4);
        for color in palette {
            assert_eq!(color, pixel(10, 20, 30));
        }
    }

    #[test]
    fn depth_zero_averages_whatever_it_gets() {
        let pixels = vec![pixel(0, 0, 0), pixel(200, 200, 200)];
        let palette = median_cut(&pixels, 0);
        assert_eq!(palette, vec![pixel(100, 100, 100)]);
    }

    #[test]
    fn an_empty_set_yields_an_empty_palette() {
        assert!(median_cut(&[], 3).is_empty());
    }

    #[test]
    fn the_split_axis_is_the_widest_channel() {
        // red spread 0..200, green/blue constant: the first split sorts on red
        let pixels = vec![pixel(200, 10, 10), pixel(0, 10, 10)];
        let palette = median_cut(&pixels, 1);
        assert_eq!(palette.len(), 2);
        assert!(palette.contains(&pixel(200, 10, 10)));
        assert!(palette.contains(&pixel(0, 10, 10)));
    }

    #[test]
    fn hex_renders_six_lowercase_digits() {
        assert_eq!(pixel(0x1a, 0x1b, 0x2e).hex(), "#1a1b2e");
        assert_eq!(pixel(0, 0, 0).hex(), "#000000");
    }

    #[test]
    fn rescale_shrinks_the_long_side_and_keeps_aspect() {
        let pixels: Vec<Rgb> = (0..200 * 100)
            .map(|i| pixel(u8::try_from(i).unwrap_or(u8::MAX), 0, 0))
            .collect();
        let (sampled, w, h) = rescale()
            .pixels(&pixels)
            .width(200)
            .height(100)
            .rescale(64)
            .call();
        assert_eq!((w, h), (64, 32));
        assert_eq!(sampled.len(), (64 * 32) as usize);
        // no rescale when already small, or when disabled
        let (s0, w0, h0) = rescale()
            .pixels(&pixels[..10])
            .width(10)
            .height(10)
            .rescale(64)
            .call();
        assert_eq!((w0, h0, s0.len()), (10, 10, 10));
    }
}
