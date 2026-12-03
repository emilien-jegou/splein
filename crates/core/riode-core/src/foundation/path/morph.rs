// Responsibility: Morphing one path into another: same-structure interpolation.

use super::{PathData, Segment};

/// The path at `t` between `from` and `to`.
///
/// Interpolation is per segment: two paths morph when their command
/// sequences are the same shape (same commands in the same order — the SVG
/// authoring rule for a morph pair), and then each numeric field lerps, so a
/// cubic morphs as a cubic rather than collapsing into its polyline.
///
/// A shape mismatch is a documented degrade, not an error: the morph holds
/// the nearer endpoint (t below one half holds `from`, at or above holds
/// `to`), which is what a crossfade would look like and keeps an animated
/// typo from snapping. A mismatch can be a legitimate runtime state (two
/// signal-driven shapes diverging), so it degrades rather than asserts.
pub fn morph(from: &PathData, to: &PathData, t: f32) -> PathData {
    if !same_shape(from, to) {
        return if t < 0.5 {
            from.clone()
        } else {
            to.clone()
        };
    }
    let k = t.clamp(0.0, 1.0);
    let lerp = |a: f32, b: f32| a + (b - a) * k;
    let lerp_n = |a: &[f32], b: &[f32]| {
        let mut out = a.to_vec();
        for (o, &v) in out.iter_mut().zip(b) {
            *o = lerp(*o, v);
        }
        out
    };
    let fields = |s: &Segment| -> Vec<f32> {
        match s {
            Segment::MoveTo(x, y) | Segment::LineTo(x, y) => vec![*x, *y],
            Segment::CubicTo(x1, y1, x2, y2, x, y) => vec![*x1, *y1, *x2, *y2, *x, *y],
            Segment::QuadTo(cx, cy, x, y) => vec![*cx, *cy, *x, *y],
            Segment::Close => Vec::new(),
        }
    };
    let rebuild = |s: &Segment, f: &[f32]| -> Segment {
        match s {
            Segment::MoveTo(..) => Segment::MoveTo(f[0], f[1]),
            Segment::LineTo(..) => Segment::LineTo(f[0], f[1]),
            Segment::CubicTo(..) => Segment::CubicTo(f[0], f[1], f[2], f[3], f[4], f[5]),
            Segment::QuadTo(..) => Segment::QuadTo(f[0], f[1], f[2], f[3]),
            Segment::Close => Segment::Close,
        }
    };
    let segments = from
        .segments
        .iter()
        .zip(&to.segments)
        .map(|(a, b)| {
            let fa = fields(a);
            if fa.is_empty() {
                Segment::Close
            } else {
                rebuild(a, &lerp_n(&fa, &fields(b)))
            }
        })
        .collect();
    PathData { segments }
}

/// Whether the two command sequences are the same shape: same length, same
/// variant per position. A curve kind may not change mid-morph — promoting a
/// quadratic to a cubic is a degree-raising conversion, its own item.
pub fn same_shape(from: &PathData, to: &PathData) -> bool {
    from.segments.len() == to.segments.len()
        && from
            .segments
            .iter()
            .zip(&to.segments)
            .all(|(a, b)| std::mem::discriminant(a) == std::mem::discriminant(b))
}
