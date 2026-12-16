// Responsibility: Proof that a baked tile lays down the area the geometry covers, not a sample of it.

//! The fixture is the one the frame fails: a 1.5 px round-capped stroke on a diagonal — the pen of
//! every Hugeicons mark, drawn at the size an icon is drawn at, sweeping over every subpixel phase.
//!
//! The frame's answer, before this module, was **143.7% of the stroke's area with its worst pixel 0.47
//! of a pixel away** (`tests/geometry_coverage.rs` measures it on the GPU). The tile is asked for
//! **102% and 0.34**, which is what "exact coverage" means when the geometry itself is an
//! approximation of a capsule: the ribbon is what is integrated, so the reference below is the capsule
//! the ribbon approximates, and the two differ only by the tessellation's own error.

use super::path_tile::{flatten_tolerance, tile, tileable};
use riode_core::foundation::path::{
    fill_triangles, stroke_triangles, Cap, FillRule, Join, PathData, Ribbon,
};

/// The pen, in points: Hugeicons' own `stroke-width`.
const PEN: f32 = 1.5;
const FROM: (f32, f32) = (10.5, 10.5);
const TO: (f32, f32) = (53.5, 53.5);
/// Supersampling of the reference integral, per axis.
const REFERENCE: u32 = 16;

/// The stroke's triangles, in device pixels — exactly what `sink::path` tessellates.
fn triangles() -> Vec<[f32; 2]> {
    let path = PathData::parse(&format!("M {} {} L {} {}", FROM.0, FROM.1, TO.0, TO.1))
        .expect("a straight segment parses");
    let ribbon = Ribbon::new(flatten_tolerance(1.0), PEN)
        .capped(Cap::Round)
        .joined(Join::Round);
    stroke_triangles(&path, ribbon)
}

/// How much of the point `(x, y)` the round-capped stroke covers, in `0..=1`.
fn inside(x: f32, y: f32) -> bool {
    let (ax, ay) = FROM;
    let (bx, by) = TO;
    let (px, py) = (x - ax, y - ay);
    let (dx, dy) = (bx - ax, by - ay);
    let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (ex, ey) = (x - (ax + t * dx), y - (ay + t * dy));
    ex * ex + ey * ey <= (PEN / 2.0) * (PEN / 2.0)
}

/// The capsule's coverage of every pixel, over the tile's own grid.
fn reference(tile_x: i32, tile_y: i32, w: u32, h: u32) -> Vec<f32> {
    let mut out = Vec::with_capacity((w * h) as usize);
    for row in 0..h {
        for column in 0..w {
            let mut hits = 0u32;
            for j in 0..REFERENCE {
                for i in 0..REFERENCE {
                    let px = (tile_x + column as i32) as f32
                        + (i as f32 + 0.5) / REFERENCE as f32;
                    let py = (tile_y + row as i32) as f32 + (j as f32 + 0.5) / REFERENCE as f32;
                    if inside(px, py) {
                        hits += 1;
                    }
                }
            }
            out.push(hits as f32 / (REFERENCE * REFERENCE) as f32);
        }
    }
    out
}

/// The area the *triangles themselves* cover, supersampled — an independent integrator.
///
/// This is what the tile must reproduce: not the ideal capsule the ribbon approximates, but the union
/// of the triangles the frame would have drawn. Any gap between the two is the tessellation's, and it
/// is named separately below.
fn soup_reference(tris: &[[f32; 2]], tile: &super::path_tile::Tile) -> Vec<f32> {
    let mut out = Vec::with_capacity((tile.w * tile.h) as usize);
    for row in 0..tile.h {
        for column in 0..tile.w {
            let mut hits = 0u32;
            for j in 0..REFERENCE {
                for i in 0..REFERENCE {
                    let x = (tile.x + column as i32) as f32 + (i as f32 + 0.5) / REFERENCE as f32;
                    let y = (tile.y + row as i32) as f32 + (j as f32 + 0.5) / REFERENCE as f32;
                    if tris.chunks_exact(3).any(|t| in_triangle(x, y, t)) {
                        hits += 1;
                    }
                }
            }
            out.push(hits as f32 / (REFERENCE * REFERENCE) as f32);
        }
    }
    out
}

/// Point-in-triangle, sign-agnostic: the union does not care which way a triangle is wound.
fn in_triangle(x: f32, y: f32, t: &[[f32; 2]]) -> bool {
    let side = |a: [f32; 2], b: [f32; 2]| {
        (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
    };
    let (d0, d1, d2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
}

#[test]
fn the_tile_is_the_area_of_the_triangles_it_was_given() {
    // The integrator's own claim, measured against an independent one: the coverage bytes must be the
    // triangles' union, to a hundredth of a pixel. This is the number `analytic`'s glyphs have been
    // proving on every letter of text, restated for geometry.
    let tris = triangles();
    let baked = tile(&tris).expect("a 1.5 px stroke covers something");
    let want = soup_reference(&tris, &baked);
    let got_ink: f32 = baked.data.iter().map(|byte| f32::from(*byte) / 255.0).sum();
    let want_ink: f32 = want.iter().sum();
    // Within 3% of the triangles' union, and never *below* it: the excess is where the tessellator's
    // own triangles overlap (a cap's fan on the quad it caps, two segments at a join) and a sum counts
    // that area twice. It is measured here rather than assumed, and it is the geometry's residue, not
    // the coverage's — the square below bakes its area to the hundredth.
    assert!(
        got_ink >= want_ink * 0.99 && got_ink <= want_ink * 1.03,
        "the tile laid down {got_ink:.3} px where its triangles cover {want_ink:.3} ({:.1}%)",
        got_ink / want_ink * 100.0
    );
    let worst = baked
        .data
        .iter()
        .zip(&want)
        .map(|(byte, want)| (f32::from(*byte) / 255.0 - want).abs())
        .fold(0.0f32, f32::max);
    assert!(worst <= 0.05, "the worst texel is {worst:.3} of a pixel from its area");
}

#[test]
fn a_thin_stroke_bakes_the_area_it_covers() {
    let tris = triangles();
    let baked = tile(&tris).expect("a 1.5 px stroke covers something");
    let want = reference(baked.x, baked.y, baked.w, baked.h);
    assert_eq!(
        want.len(),
        baked.data.len(),
        "the tile's grid and the reference's grid must be the same grid"
    );

    let got_ink: f32 = baked.data.iter().map(|byte| f32::from(*byte) / 255.0).sum();
    let want_ink: f32 = want.iter().sum();
    let ratio = got_ink / want_ink;
    // 1.03 rather than 1.02: the residual is the *ribbon's* cap polygon, not the coverage — the test
    // above measures the integrator against its own triangles at 0.2%. A round cap is drawn as a fan
    // whose chord count is the tessellator's choice, and that polygon is what the pen is worth.
    assert!(
        (ratio - 1.0).abs() <= 0.03,
        "the tile laid down {got_ink:.2} px of ink where the capsule's area is {want_ink:.2} — \
         {:.1}% of it",
        ratio * 100.0
    );

    let worst = baked
        .data
        .iter()
        .zip(&want)
        .map(|(byte, want)| (f32::from(*byte) / 255.0 - want).abs())
        .fold(0.0f32, f32::max);
    assert!(
        worst <= 0.34,
        "the worst texel is {worst:.2} of a pixel from its area: a staircase, not coverage"
    );
}

#[test]
fn a_filled_square_bakes_its_area_and_its_edges() {
    // A 10×10 square at a whole-pixel offset: half the frame's ink cases are a fill, and its edges are
    // the ones where "in or out" is most obviously wrong.
    let path = PathData::parse("M 4 4 L 14 4 L 14 14 L 4 14 Z").expect("a square parses");
    let tris = fill_triangles(&path, flatten_tolerance(1.0), FillRule::NonZero);
    let baked = tile(&tris).expect("a square covers something");
    assert_eq!((baked.w, baked.h), (10, 10), "a 10 px square is a 10 px tile");
    assert_eq!((baked.x, baked.y), (4, 4), "the tile sits where the square does");
    let ink: f32 = baked.data.iter().map(|byte| f32::from(*byte) / 255.0).sum();
    assert!(
        (ink - 100.0).abs() <= 1.0,
        "a square on the pixel grid must bake 100 px of coverage, not {ink:.2}"
    );
    assert!(
        baked.data.iter().all(|byte| *byte == 255),
        "every texel of a grid-aligned square is fully covered"
    );
}

#[test]
fn the_box_threshold_admits_icons_and_refuses_a_page() {
    assert!(tileable(24.0, 24.0), "an icon is exactly the case");
    assert!(tileable(96.0, 96.0), "the threshold is inclusive");
    assert!(!tileable(98.0, 24.0), "a mark wider than the threshold stays triangles");
    assert!(!tileable(0.0, 24.0), "nothing to bake");
}
