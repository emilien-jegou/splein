// Responsibility: Tests text-shadow geometry, kernels, and cache identity.

use super::*;
use riode_core::scene::glyph_shadow::GlyphShadowLayer;

fn layer(dx: f32, dy: f32, sigma: f32, spread: f32) -> GlyphShadowLayer {
    GlyphShadowLayer {
        dx,
        dy,
        sigma,
        spread,
        opacity: 1.0,
    }
}

#[test]
fn a_soft_layer_reaches_the_blur_stage_instead_of_the_old_skip() {
    // The stage the previous iteration warned about and dropped.
    assert_eq!(stage_of(&layer(0.0, 2.0, 6.0, 0.0)), ShadowStage::Blur);
    // Spread-only layers blur too (the dilate path), they do not skip.
    assert_eq!(stage_of(&layer(0.0, 0.0, 0.0, 2.0)), ShadowStage::Blur);
    assert_eq!(stage_of(&layer(0.0, 0.0, 0.0, 0.0)), ShadowStage::Skip);
    assert_eq!(
        stage_of(&layer(2.0, 2.0, 0.0, 0.0)),
        ShadowStage::OffsetCopy
    );
}

#[test]
fn sigma_scales_with_the_device_ratio() {
    assert_eq!(sigma_device(6.0, 1.0), 6.0);
    assert_eq!(sigma_device(6.0, 2.0), 12.0, "logical px scaled by dpr");
    assert_eq!(sigma_device(3.0, 0.5), 1.5);
}

#[test]
fn gaussian_kernel_is_normalised_symmetric_and_capped() {
    let (w, half) = gaussian_weights(6.0);
    assert_eq!(half, 18, "ceil(3 sigma)");
    assert_eq!(w.len(), 2 * half + 1);
    assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4, "normalised");
    assert!((w[0] - *w.last().unwrap()).abs() < 1e-6, "symmetric");
    assert!(w[half] > w[half + 1], "peaked at the centre");
    let (_, capped) = gaussian_weights(100.0);
    assert_eq!(capped, MAX_HALF_WIDTH, "taps capped");
    let (zero, zhalf) = gaussian_weights(0.0);
    assert_eq!(zhalf, 0, "identity kernel");
    assert_eq!(zero, vec![1.0]);
}

#[test]
fn cache_key_tracks_every_parameter_the_blur_depends_on() {
    let id = 42u64;
    let base = cache_key(id, &Color::BLACK, &layer(0.0, 2.0, 6.0, 0.0), 1.0);
    assert_eq!(
        base,
        cache_key(id, &Color::BLACK, &layer(0.0, 2.0, 6.0, 0.0), 1.0),
        "same everything, same key"
    );
    for (what, other) in [
        (
            "offset",
            cache_key(id, &Color::BLACK, &layer(0.0, 3.0, 6.0, 0.0), 1.0),
        ),
        (
            "sigma",
            cache_key(id, &Color::BLACK, &layer(0.0, 2.0, 7.0, 0.0), 1.0),
        ),
        (
            "spread",
            cache_key(id, &Color::BLACK, &layer(0.0, 2.0, 6.0, 1.0), 1.0),
        ),
        (
            "opacity",
            cache_key(
                id,
                &Color::BLACK,
                &GlyphShadowLayer {
                    dx: 0.0,
                    dy: 2.0,
                    sigma: 6.0,
                    spread: 0.0,
                    opacity: 0.5,
                },
                1.0,
            ),
        ),
        (
            "colour",
            cache_key(
                id,
                &Color::rgb(1.0, 0.0, 0.0),
                &layer(0.0, 2.0, 6.0, 0.0),
                1.0,
            ),
        ),
        (
            "dpr",
            cache_key(id, &Color::BLACK, &layer(0.0, 2.0, 6.0, 0.0), 2.0),
        ),
        (
            "run",
            cache_key(43, &Color::BLACK, &layer(0.0, 2.0, 6.0, 0.0), 1.0),
        ),
    ] {
        assert_ne!(base, other, "{what} must invalidate the cache key");
    }
}

#[test]
fn a_moved_run_is_a_new_identity_a_stationary_one_keeps_its_key() {
    let origin = Point::new(10.0, 20.0);
    let run = Arc::new(riode_core::scene::GlyphRun {
        fonts: Vec::new(),
        lines: Vec::new(),
    });
    let a = run_identity(&run, &origin);
    assert_eq!(
        a,
        run_identity(&run, &origin),
        "stationary run: same identity"
    );
    assert_ne!(
        a,
        run_identity(&run, &Point::new(10.5, 20.0)),
        "a moved run re-renders (its identity changed)"
    );
}

#[test]
fn target_rect_pads_by_reach_and_clamps_to_the_viewport() {
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build();
    let ink = ResolvedRect::builder()
        .x(10.0)
        .y(10.0)
        .width(20.0)
        .height(10.0)
        .build();
    // sigma 6 -> 3*6*1 = 18 pad; dy 2 -> +2; scale 1.
    let t = target_rect(ink, &layer(0.0, 2.0, 6.0, 0.0), 1.0, &viewport).unwrap();
    // Raw pad box -10..50.5, clamped to the viewport on the left.
    assert_eq!((t.x, t.y), (0.0, 0.0));
    assert!(t.right() >= ink.right() + 18.0, "right reach = 3 sigma");
    assert!(
        t.bottom() >= ink.bottom() + 20.0,
        "bottom reach = 3 sigma + |dy|"
    );
    // Ink outside the viewport: nothing to paint.
    assert!(target_rect(
        ResolvedRect::builder()
            .x(200.0)
            .y(10.0)
            .width(20.0)
            .height(10.0)
            .build(),
        &layer(0.0, 2.0, 6.0, 0.0),
        1.0,
        &viewport
    )
    .is_none());
}

#[test]
fn ink_bounds_are_the_vertex_union() {
    let v = |x: f32, y: f32| GlyphVertex {
        pos: [x, y],
        uv: [0.0; 2],
        color: [0.0; 4],
    };
    let b = verts_ink_bounds(&[v(5.0, 7.0), v(1.0, 9.0), v(3.0, 2.0)]);
    assert_eq!((b.x, b.y, b.width, b.height), (1.0, 2.0, 4.0, 7.0));
}
