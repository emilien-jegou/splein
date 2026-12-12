// Responsibility: The colour class, witnessed — a vendored colour face produces an RGBA payload, it
// survives the bitmap cache, and the coverage atlas refuses it rather than mangling it.
//
//! `adversarial.md` T06's last class was "a colour glyph reaches the rasterizer and is dropped", and
//! for months the honest note beside it was that *no face in this repository maps an emoji*, so no
//! probe could drive the path. That is over: `assets/noto-color-emoji.ttf` is a CBDT face (Noto Color
//! Emoji 2.051, OFL-1.1), and these probes are what it exists for.
//!
//! What is asserted here is the *data path*, not the drawing: the payload is kept whole and marked as
//! colour, and the coverage atlas is handed nothing. The RGBA page and its pipeline are
//! `roadmap/architecture-text.md` Phase 4, and until they land a colour glyph still draws as nothing —
//! the difference is that it is now a measured nothing with the pixels in hand, rather than a payload
//! thrown away at raster time.

use super::probe_support::*;
use super::residency::{glyph_entry, GlyphRequest};
use super::super::imports::*;
use riode_core::scene::glyph::{FontData, FontRef};
use std::sync::Arc;

/// The vendored colour face, beside the variable Inter this project already ships.
const COLOUR_FONT: &[u8] = include_bytes!("../../../../../primitives/assets/noto-color-emoji.ttf");

/// A colour emoji this face maps, and the glyph id it maps to.
fn colour_glyph() -> u32 {
    let font = swash::FontRef::from_index(COLOUR_FONT, 0).expect("Noto Color Emoji parses");
    let id = font.charmap().map('\u{1F600}');
    assert_ne!(id, 0, "the vendored face has to map the glyph this probe drives");
    u32::from(id)
}

/// One face as the glyph pipeline holds it: bytes plus the index inside a collection.
fn face(name: &str, bytes: &'static [u8]) -> FontRef {
    FontRef::from(Arc::new(FontData::new(
        name,
        Arc::new(bytes.to_vec()),
        0,
    )))
}

/// Rasterizes one glyph and hands back what the rasterizer produced.
fn rasterize(raster: &GlyphRasterizer, font: &FontRef, glyph_id: u32) -> Option<(Ink, usize, u32, u32)> {
    raster.raster_exact_scaled(font, glyph_id, 32.0, 0, 0, 1.0, |bitmap: Option<GlyphBitmap<'_>>| {
        bitmap.map(|bitmap| (bitmap.ink, bitmap.data.len(), bitmap.width, bitmap.height))
    })
}

#[test]
fn a_colour_face_produces_an_rgba_payload_the_coverage_path_cannot_hold() {
    let raster = GlyphRasterizer::new();
    let font = face("Noto Color Emoji", COLOUR_FONT);

    let (ink, len, width, height) =
        rasterize(&raster, &font, colour_glyph()).expect("the face draws this glyph");

    assert_eq!(
        ink,
        Ink::Colour,
        "a CBDT strike is a picture; treating it as coverage is what painted a quarter of the colours"
    );
    assert!(width > 0 && height > 0, "a colour glyph has a bitmap, not a bounding box");
    assert_eq!(
        len,
        (width * height) as usize * 4,
        "four bytes per texel is the whole difference between the two payloads"
    );
}

#[test]
fn the_payload_survives_the_bitmap_cache_so_a_second_frame_costs_no_rasterizing() {
    let raster = GlyphRasterizer::new();
    let font = face("Noto Color Emoji", COLOUR_FONT);
    let glyph_id = colour_glyph();

    let first = rasterize(&raster, &font, glyph_id).expect("first raster");
    let second = rasterize(&raster, &font, glyph_id).expect("cached raster");

    assert_eq!(first, second, "the cached entry says the same thing as the fresh one");
    assert_eq!(second.0, Ink::Colour, "a cache hit must not lose what the payload is");
    // Two lookups, and both of them hits: the first call renders and then reads its own entry
    // back out of the cache (which is how an entry over the budget cap is still drawn), and the
    // second call is served outright. One rasterization for two asks is the property.
    assert_eq!(
        raster.stats().bitmap_hits,
        2,
        "the picture is read back from the cache, not rasterized twice"
    );
    assert_eq!(raster.stats().bitmap_misses, 0, "nothing failed to rasterize");
}

#[test]
fn an_ordinary_outline_still_reports_coverage_so_the_two_classes_cannot_be_confused() {
    let raster = GlyphRasterizer::new();
    let font = face("Inter", FONT);
    let glyph_id = u32::from(charmap().map('H'));

    let (ink, len, width, height) = rasterize(&raster, &font, glyph_id).expect("Inter draws an H");

    assert_eq!(ink, Ink::Mask, "an outline is coverage and must stay on the R8 path");
    assert_eq!(len, (width * height) as usize, "one byte per texel");
}

/// One request for the emoji, through the same funnel the emit path uses.
fn request<'a>(font: &'a FontRef, glyph_id: u32) -> GlyphRequest<'a> {
    GlyphRequest {
        key: GlyphRasterizer::atlas_key(font, glyph_id, 32.0),
        phase: 0,
        scale_q16: 256,
        quanta: (0, 0),
        raster_scale: 1.0,
        font,
        glyph_id,
        size: 32.0,
    }
}

#[test]
fn a_colour_glyph_lands_in_a_colour_page_and_resolves_to_a_quad() {
    pollster::block_on(async {
        let gpu = headless().await;
        let mut atlas = atlas_for(&gpu);
        let raster = GlyphRasterizer::new();
        let font = face("Noto Color Emoji", COLOUR_FONT);
        let glyph_id = colour_glyph();

        let entry = glyph_entry(
            &raster,
            &mut atlas,
            &gpu.device,
            &gpu.queue,
            &request(&font, glyph_id),
        )
        .expect("a colour glyph is placed now, not refused");

        assert_eq!(
            atlas.page(entry.page).map(|page| page.ink()),
            Some(Ink::Colour),
            "a four-byte-texel picture belongs in a colour page, and the page is what tells the \
             draw which shader to bind"
        );
        assert!(entry.w > 0 && entry.h > 0, "the quad covers the strike's bitmap");
        assert_eq!(
            raster.stats().colour_glyphs,
            1,
            "the colour class is still counted, so a frame trace says how many it drew"
        );
    });
}
