// Responsibility: The single sizing policy every compile-time asset bake shares.

/// Largest edge any baked texture may have.
///
/// A GPU can allocate far more than this, but an asset pipeline that silently
/// ships a 8000px texture into a UI frame is a bug in the caller, not a feature.
pub const MAX_TEXTURE_EDGE: u32 = 2048;

/// Resolve a requested size against the source's natural size, preserving
/// aspect ratio when only one axis is given and clamping to
/// [`MAX_TEXTURE_EDGE`].
///
/// This is the one place sizing is decided. The bytes in the journal and the
/// pixels in the artifact must agree; when the same arithmetic lived in two
/// crates they could not be changed together.
pub fn fit_within(original: (f32, f32), target: (Option<f32>, Option<f32>)) -> (u32, u32) {
    let (orig_w, orig_h) = original;
    if orig_w <= 0.0 || orig_h <= 0.0 {
        return (1, 1);
    }

    let (mut w, mut h) = match target {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, (w * orig_h / orig_w).round()),
        (None, Some(h)) => ((h * orig_w / orig_h).round(), h),
        (None, None) => (orig_w, orig_h),
    };

    let max = MAX_TEXTURE_EDGE as f32;
    if w > max || h > max {
        let factor = (max / w).min(max / h);
        w *= factor;
        h *= factor;
    }

    ((w.round() as u32).max(1), (h.round() as u32).max(1))
}
