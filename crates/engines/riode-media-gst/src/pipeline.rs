// Responsibility: What a sample is — a frame, its timestamp, and the pixels tightly packed.

use std::time::Duration;

use gstreamer as gst;
use riode_core::scene::image::ImageSource;
use riode_media::DecodedFrame;

/// The frame size the negotiated caps state, when they state one.
pub(crate) fn frame_size(caps: &gst::CapsRef) -> Option<(u32, u32)> {
    let structure = caps.structure(0)?;
    let width = u32::try_from(structure.get::<i32>("width").ok()?).ok()?;
    let height = u32::try_from(structure.get::<i32>("height").ok()?).ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

/// One sample as a frame, or `None` when it is not a frame this crate can hand on.
pub(crate) fn frame_of(sample: &gst::Sample) -> Option<DecodedFrame> {
    let buffer = sample.buffer()?;
    let pts = buffer
        .pts()
        .map(|at| Duration::from_nanos(at.nseconds()))
        .unwrap_or_default();
    let (width, height) = frame_size(sample.caps()?)?;
    let map = buffer.map_readable().ok()?;
    let pixels = pack(map.as_slice(), width, height)?;
    Some(DecodedFrame {
        image: ImageSource::from_straight_rgba8(width, height, pixels),
        pts,
    })
}

/// Rows out of a buffer that may carry stride padding.
///
/// `videoconvert` emits tightly packed frames, so the fast path is a copy of the whole buffer; a padded
/// buffer is read row by row rather than refused, because the stride is the buffer's business and not
/// a reason to lose a frame.
fn pack(data: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let row = usize::try_from(width).ok()? * 4;
    let rows = usize::try_from(height).ok()?;
    if row == 0 || rows == 0 {
        return None;
    }
    let stride = data.len() / rows;
    if stride < row {
        return None;
    }
    if stride == row {
        return Some(data.to_vec());
    }
    let mut out = Vec::with_capacity(row * rows);
    for line in 0..rows {
        let start = line * stride;
        out.extend_from_slice(data.get(start..start + row)?);
    }
    Some(out)
}
