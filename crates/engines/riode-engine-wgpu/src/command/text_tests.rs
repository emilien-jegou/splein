// Responsibility: The raster-scale policy — how much magnification a placement asks the atlas to
// rasterize glyph coverage at.

use super::text::magnification::raster_scale;
use riode::foundation::Transform;

/// A rotation and a translation move quads without magnifying anything: the singular values of a
/// rotation are both 1, so neither may ask for more coverage than the device scale.
#[test]
fn rotation_and_translation_do_not_change_the_raster_scale() {
    assert_eq!(raster_scale(1.0, Transform::IDENTITY), 1.0);
    assert_eq!(raster_scale(2.0, Transform::IDENTITY), 2.0);
    assert_eq!(raster_scale(1.0, Transform::from_translation(7.5, -3.25)), 1.0);
    let rotated = raster_scale(1.0, Transform::from_rotation_degrees(31.0));
    assert!((rotated - 1.0).abs() < 1e-5, "rotation scaled the raster to {rotated}");
}

/// A uniform scale is the case the policy exists for: a run drawn at 2x is rasterized at 2x, so
/// its coverage has the resolution its quads do.
#[test]
fn a_uniform_scale_reaches_the_raster() {
    assert_eq!(raster_scale(1.0, Transform::from_scale(2.0, 2.0)), 2.0);
    assert_eq!(raster_scale(2.0, Transform::from_scale(2.0, 2.0)), 4.0);
    assert_eq!(raster_scale(1.0, Transform::from_scale(0.5, 0.5)), 0.5);
}

/// A non-uniform scale follows the axis it magnifies, not the area it covers (T07).
///
/// This is the case the area measure got wrong: `sqrt|det|` of a 4:1 stretch is 2, so the coverage
/// was rasterized at 2x and stretched fourfold on its long axis — the axis that needs the texels is
/// the one that had half of them. The largest singular value is 4, which is what the coverage has to
/// survive. Shear counts for the same reason: it lengthens one direction, so it magnifies it.
#[test]
fn a_non_uniform_scale_follows_its_magnified_axis() {
    let stretched = raster_scale(1.0, Transform::from_scale(4.0, 1.0));
    assert!((stretched - 4.0).abs() < 1e-5, "a 4:1 stretch rasterized at {stretched}");
    let other_axis = raster_scale(1.0, Transform::from_scale(1.0, 4.0));
    assert!(
        (other_axis - stretched).abs() < 1e-6,
        "the answer must not depend on which axis carries the stretch"
    );
    let sheared = raster_scale(1.0, Transform { c: 0.75, ..Transform::IDENTITY });
    assert!(sheared > 1.0, "a sheared run kept a 1x raster: {sheared}");
}

/// The clamp is a memory bound: a transform may ask for 100x, the atlas answers with 4x.
#[test]
fn the_clamp_bounds_what_one_run_can_ask_for() {
    assert_eq!(raster_scale(1.0, Transform::from_scale(100.0, 100.0)), 4.0);
    assert_eq!(raster_scale(1.0, Transform::from_scale(0.01, 0.01)), 0.25);
    // A collapsed axis is not the same as a collapsed placement: `[[1, 0], [0, 0]]` has singular
    // values 1 and 0, so the untouched axis still asks for 1x. The area measure answered 0 here,
    // which said the coverage needed nothing — the one direction it still covers needs it all.
    let flat = raster_scale(1.0, Transform { d: 0.0, ..Transform::IDENTITY });
    assert_eq!(flat, 1.0);
    // A matrix with no scale at all is the case the clamp floor exists for.
    let nothing = raster_scale(
        1.0,
        Transform {
            a: 0.0,
            d: 0.0,
            ..Transform::IDENTITY
        },
    );
    assert_eq!(nothing, 0.25);
}

mod residency {
    use super::super::{Batch, Color, GlyphAtlas, GlyphRasterizer, Point, Transform};
    use super::super::super::context::WgpuContext;
    use super::super::super::pipeline::glyph_bind_layout;
    use riode::runtime::{Marker, set_demanded_markers, take_semantic_marker_samples};
    use riode::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};
    use std::sync::Arc;

    const FONT: &[u8] = include_bytes!("../../../../core/riode-elements/assets/inter-var.ttf");

    /// One line of eleven glyphs at 16 px, pen positions deliberately fractional so the subpixel
    /// phases the atlas keys on are exercised rather than trivially zero.
    fn run() -> GlyphRun {
        let face = swash::FontRef::from_index(FONT, 0).expect("Inter parses");
        let charmap = face.charmap();
        let fonts = vec![FontRef::from(Arc::new(FontData::new(
            "Inter",
            Arc::new(FONT.to_vec()),
            0,
        )))];
        GlyphRun {
            fonts,
            lines: vec![GlyphLine {
                font_size: 16.0,
                align_offset: 0.0,
                glyphs: "Hamburge".chars().enumerate().map(|(i, c)| GlyphPoint {
                    id: u32::from(charmap.map(c)),
                    x: i as f32 * 9.375,
                    y: 0.0,
                    font: 0,
                    size: 16.0,
                }).collect(),
            }],
        }
    }

    /// T08: a glyph the atlas already holds is drawn from its slot, not rasterized again.
    ///
    /// The bitmap cache is a much smaller bound than the atlas (4–64 MiB of CPU bitmaps against a
    /// retained GPU copy), so the state this probe builds is one a live renderer reaches on its
    /// own: every slot resident, every bitmap gone. Asking the rasterizer first — which is what the
    /// emit path did — meant extracting the outline and re-integrating its coverage to rediscover a
    /// placement the atlas had kept, so residency saved the upload and nothing else.
    #[test]
    fn a_resident_glyph_is_drawn_without_touching_the_bitmap_cache() {
        pollster::block_on(async {
            let gpu = WgpuContext::init_headless(64, 64)
                .await
                .expect("headless WGPU context");
            let sampler = || Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor::default()));
            let mut atlas = GlyphAtlas::new(
                &gpu.device,
                Arc::new(glyph_bind_layout(&gpu.device)),
                sampler(),
                sampler(),
                Arc::clone(gpu.meter()),
            );
            let raster = GlyphRasterizer::new();
            let mut batch = Batch::new();
            let run = Arc::new(run());
            let color = Color::hex(0xFFFFFF);
            set_demanded_markers(&[Marker::GlyphRaster]);

            let draw = |origin: (f32, f32), batch: &mut Batch, atlas: &mut GlyphAtlas| {
                batch.emit_text(
                    &Point::new(origin.0, origin.1),
                    &run,
                    color,
                    &raster,
                    atlas,
                    &gpu.device,
                    &gpu.queue,
                    Transform::IDENTITY,
                    1.0,
                    None,
                );
                batch.glyph_verts.len()
            };

            // Frame one: nothing is resident, so every glyph is rasterized and placed.
            let cold = draw((12.0, 40.0), &mut batch, &mut atlas);
            let slots = batch.atlas_slots.len();
            assert!(cold > 0 && slots > 0, "frame one drew nothing");
            let rasterized = take_semantic_marker_samples().calls(Marker::GlyphRaster);
            assert_eq!(
                rasterized, slots as u64,
                "frame one must rasterize each glyph it places"
            );

            // Every slot stays; the bitmaps do not.
            raster.clear_bitmap_cache();
            assert_eq!(raster.stats().bitmap_entries, 0);
            let hits = raster.stats().bitmap_hits;

            // Frame two: an integer pen shift keeps every subpixel phase, so these are the same
            // slots — the fast path's own case.
            batch.reset();
            let warm = draw((13.0, 40.0), &mut batch, &mut atlas);
            assert_eq!(warm, cold, "a resident glyph stopped being drawn");
            let stats = raster.stats();
            assert_eq!(
                stats.bitmap_hits, hits,
                "the resident path consulted the CPU bitmap cache"
            );
            assert_eq!(
                stats.bitmap_entries, 0,
                "a resident glyph was rasterized again after its bitmap was evicted"
            );
            assert_eq!(
                take_semantic_marker_samples().calls(Marker::GlyphRaster),
                0,
                "a resident glyph cost a rasterization"
            );
        });
    }
}
