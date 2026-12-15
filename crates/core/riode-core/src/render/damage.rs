// Responsibility: Turning a frame's damage region into the integer tiles a compositor is told about.

//! Damage as the outside world hears it.
//!
//! A damage region is fractional — it is scene geometry rounded to texels — while a compositor
//! takes integers: `wl_surface::damage_buffer` today, `Surface.setDamageRect` and DXGI dirty rects
//! on the backends still to come. Somebody has to decide how a box becomes pixels, and it has to
//! be *one* decision: two backends that round differently are two backends whose uploads and
//! advertised damage disagree, which shows up as a one-pixel seam that appears on some frames and
//! not others.
//!
//! The rule is `floor` the origin, `ceil` the far edge, drop what clamps to nothing. Outward rather
//! than nearest, so the advertised tile always covers the pixels written — a tile one texel too
//! large is wasted compositing, a tile one texel too small is content the screen never shows. Same
//! rule as [`ResolvedRect::snapped_to_texels`], applied to a buffer rather than to a capture.
//!
//! It lives here rather than in a backend for the reason this module's header gives: two backends
//! need it, and it is pixel math, not a platform.

use super::super::foundation::narrow::{self, Rounding};
use super::super::foundation::ResolvedRect;
use super::hint::DamageRegion;

/// Clamped integer damage tile: origin plus extent, in buffer pixels.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DamageTile {
    /// Left edge, floored and clamped to the buffer.
    pub x: u32,
    /// Top edge, floored and clamped to the buffer.
    pub y: u32,
    /// Width, ceiled and clamped to the buffer.
    pub w: u32,
    /// Height, ceiled and clamped to the buffer.
    pub h: u32,
}

/// Union of the frame damage region and extra damage, clamped to `w`x`h`.
///
/// Degenerate (empty or fully offscreen) rects are dropped, so uploaded pixels and advertised
/// damage agree exactly. `extra_damage` exists because a backend may paint more than the scene
/// damaged: a resized or newly mapped surface repaints everything, and that has to be advertised
/// too.
#[bon::builder]
pub fn damage_tiles(
    damage: &DamageRegion,
    extra_damage: &[ResolvedRect],
    w: u32,
    h: u32,
) -> Vec<DamageTile> {
    let mut tiles = Vec::new();
    let mut push = |rect: &ResolvedRect| {
        // Near edges round out and far edges round in, and each is clamped to the
        // frame it is drawn into — `narrow` is where that happens for every
        // coordinate in the render path, so a rect that runs off the frame cannot
        // wrap here.
        let x = narrow::whole(rect.x, Rounding::Floor);
        let y = narrow::whole(rect.y, Rounding::Floor);
        let r = narrow::bounded(rect.right(), w, Rounding::Ceil);
        let b = narrow::bounded(rect.bottom(), h, Rounding::Ceil);
        if r > x && b > y {
            tiles.push(DamageTile {
                x,
                y,
                w: r - x,
                h: b - y,
            });
        }
    };
    for rect in damage.rects() {
        push(rect);
    }
    for rect in extra_damage {
        push(rect);
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(rects: &[(f32, f32, f32, f32)]) -> DamageRegion {
        let mut r = DamageRegion::new();
        for (x, y, w, h) in rects {
            r.push(
                ResolvedRect::builder()
                    .x(*x)
                    .y(*y)
                    .width(*w)
                    .height(*h)
                    .build(),
            );
        }
        r
    }

    #[test]
    fn tiles_clamp_fractional_damage_to_buffer_pixels() {
        let tiles = damage_tiles()
            .damage(&region(&[(10.5, 20.5, 30.0, 40.0)]))
            .extra_damage(&[])
            .w(800)
            .h(600)
            .call();
        assert_eq!(
            tiles,
            vec![DamageTile {
                x: 10,
                y: 20,
                w: 31,
                h: 41,
            }]
        );
    }

    #[test]
    fn tiles_drop_degenerate_and_offscreen_rects() {
        let tiles = damage_tiles()
            .damage(&region(&[
                (0.0, 0.0, 0.0, 8.0),
                (900.0, 900.0, 8.0, 8.0),
                (4.0, 4.0, 8.0, 8.0),
            ]))
            .extra_damage(&[])
            .w(800)
            .h(600)
            .call();
        assert_eq!(
            tiles,
            vec![DamageTile {
                x: 4,
                y: 4,
                w: 8,
                h: 8
            }]
        );
    }

    #[test]
    fn tiles_union_extra_damage() {
        let tiles = damage_tiles()
            .damage(&region(&[(0.0, 0.0, 8.0, 8.0)]))
            .extra_damage(&[ResolvedRect::builder()
                .x(100.0)
                .y(100.0)
                .width(8.0)
                .height(8.0)
                .build()])
            .w(800)
            .h(600)
            .call();
        assert_eq!(tiles.len(), 2);
    }
}
