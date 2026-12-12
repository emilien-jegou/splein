// Responsibility: What every emit-path probe needs — the shipped face, one run of text, a headless
// device, an atlas on it, and one emitted frame.

use super::super::super::context::WgpuContext;
use super::super::super::glyph::glyph_cache::GlyphCacheBudget;
use super::super::super::pipeline::glyph_bind_layout;
use super::super::{
    Batch, Color, Coverage, GlyphAtlas, GlyphKey, GlyphRasterizer, Ink, Point, SlotKey, Transform,
};
use riode_core::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};
use std::sync::Arc;

/// The variable Inter this project ships, so a probe never depends on a system font.
pub(crate) const FONT: &[u8] = include_bytes!("../../../../../primitives/assets/inter-var.ttf");

/// The face's character map, for the probes that ask what it can draw at all.
pub(crate) fn charmap() -> swash::Charmap<'static> {
    swash::FontRef::from_index(FONT, 0)
        .expect("Inter parses")
        .charmap()
}

/// One line of eight glyphs at 16 px, pens deliberately fractional so the subpixel phases the
/// atlas keys on are exercised rather than trivially zero.
pub(crate) fn run() -> GlyphRun {
    let charmap = charmap();
    GlyphRun {
        fonts: vec![FontRef::from(Arc::new(FontData::new(
            "Inter",
            Arc::new(FONT.to_vec()),
            0,
        )))],
        lines: vec![GlyphLine {
            font_size: 16.0,
            align_offset: 0.0,
            glyphs: "Hamburge"
                .chars()
                .enumerate()
                .map(|(i, c)| GlyphPoint {
                    id: u32::from(charmap.map(c)),
                    x: i as f32 * 9.375,
                    y: 0.0,
                    font: 0,
                    size: 16.0,
                })
                .collect(),
        }],
    }
}

pub(crate) async fn headless() -> WgpuContext {
    WgpuContext::init_headless(64, 64)
        .await
        .expect("headless WGPU context")
}

pub(crate) fn atlas_for(gpu: &WgpuContext) -> GlyphAtlas {
    let sampler = || Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor::default()));
    GlyphAtlas::new(
        &gpu.device,
        Arc::new(glyph_bind_layout(&gpu.device)),
        sampler(),
        sampler(),
        Arc::clone(gpu.meter()),
    )
}

/// Emits one frame of `run` at `origin` into a fresh batch, and hands the batch back.
pub(crate) fn draw(
    gpu: &WgpuContext,
    raster: &GlyphRasterizer,
    atlas: &mut GlyphAtlas,
    run: &Arc<GlyphRun>,
    origin: (f32, f32),
) -> Batch {
    draw_with_budget(gpu, raster, atlas, run, origin)
}

fn draw_with_budget(
    gpu: &WgpuContext,
    raster: &GlyphRasterizer,
    atlas: &mut GlyphAtlas,
    run: &Arc<GlyphRun>,
    origin: (f32, f32),
) -> Batch {
    let mut batch = Batch::new();
    batch.emit_text(
        &Point::new(origin.0, origin.1),
        run,
        Color::hex(0xFFFFFF),
        raster,
        atlas,
        &gpu.device,
        &gpu.queue,
        Transform::IDENTITY,
        1.0,
        None,
    );
    batch
}

/// A rasterizer under a pinned budget, which is what a memory-bounded target asks for.
pub(crate) fn pinned(bytes: usize) -> GlyphRasterizer {
    GlyphRasterizer::with_budget(GlyphCacheBudget {
        min_bytes: bytes,
        max_bytes: bytes,
    })
}

/// Fills every atlas page with a bitmap too large to share a page with another, so the next
/// glyph finds the atlas full. Returns the number of pages it filled.
pub(crate) fn fill_every_page(gpu: &WgpuContext, atlas: &mut GlyphAtlas) -> usize {
    let big = vec![255u8; 2040 * 2040];
    let mut filled = 0;
    for i in 0..8u64 {
        let coverage = Coverage {
            w: 2040,
            h: 2040,
            left: 0,
            top: 0,
            data: &big,
            ink: Ink::Mask,
        };
        if atlas
            .insert(
                &gpu.device,
                &gpu.queue,
                SlotKey::new(GlyphKey(100 + i), 0, 16),
                &coverage,
            )
            .is_none()
        {
            break;
        }
        filled += 1;
    }
    filled
}
