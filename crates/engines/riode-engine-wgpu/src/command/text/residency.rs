// Responsibility: One glyph's residency decision — whether the atlas already holds its coverage,
// and the rasterization that gives it one when it does not.

use super::*;

/// What one glyph asks the atlas for.
///
/// The three identity fields answer "is it resident"; the rest is what a miss has to rasterize to
/// fill the slot.
pub(super) struct GlyphRequest<'a> {
    pub key: GlyphKey,
    pub phase: u8,
    pub scale_q16: u16,
    /// The subpixel phase split the rasterizer is asked for: X quarters, Y bins.
    pub quanta: (u8, u8),
    /// The magnification the coverage has to survive (`magnification::raster_scale`).
    pub raster_scale: f32,
    pub font: &'a FontRef,
    pub glyph_id: u32,
    pub size: f32,
}

/// The atlas slot for one glyph: the resident slot when the atlas already holds coverage at this
/// phase and scale, or the slot a fresh rasterization was placed into when it does not.
///
/// **Residency is tested first, and the order is the point.** The bitmap cache is a smaller bound
/// than the atlas — 4 to 64 MiB of CPU bitmaps against a retained, ready-to-sample copy on the GPU
/// — so a glyph can be resident and gone from the CPU cache. Asking the rasterizer first meant
/// re-extracting the outline and re-integrating its coverage to rediscover a placement the atlas
/// had kept, and even on a bitmap-cache hit it cost a map lookup under a lock to learn nothing.
/// The placement bearings travel with the slot (`AtlasEntry::left`/`top`), so the whole path from
/// "resident" to "quad" is one lookup, no lock, and no pixel work.
///
/// The `None` case is the rasterizer's own refusal (an empty glyph such as a space, a face whose
/// glyph has no bitmap, an atlas that refused the cell): the caller draws nothing, exactly as
/// before.
///
/// Both kinds go in. The bitmap carries its `Ink`, the atlas files it into a page of that kind (the
/// page's texture format, upload stride and shelf arithmetic all follow the texel size), and the draw
/// picks its fragment shader from the page — so the refusal this function used to perform is now the
/// page's job to satisfy rather than the glyph's to survive.
pub(super) fn glyph_entry(
    raster: &GlyphRasterizer,
    atlas: &mut GlyphAtlas,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    request: &GlyphRequest<'_>,
) -> Option<AtlasEntry> {
    let slot = SlotKey::new(request.key, request.phase, request.scale_q16);
    if let Some(resident) = atlas.get(slot) {
        return Some(resident);
    }
    let (qx, qy) = request.quanta;
    let mut placed = None;
    raster.raster_exact_scaled(
        request.font,
        request.glyph_id,
        request.size,
        qx,
        qy,
        request.raster_scale,
        &mut |bitmap: Option<GlyphBitmap<'_>>| {
            let Some(bitmap) = bitmap else {
                return;
            };
            placed = atlas.insert(
                device,
                queue,
                slot,
                &Coverage {
                    w: bitmap.width,
                    h: bitmap.height,
                    left: bitmap.left,
                    top: bitmap.top,
                    data: bitmap.data,
                    ink: bitmap.ink,
                },
            );
        },
    );
    placed
}
