// Responsibility: Merges the glyph stack's two counter owners into one frame's report.

use super::WgpuRenderer;

impl WgpuRenderer {
    /// This frame's glyph counts: the two owners merged, then differenced against the last frame.
    ///
    /// The rasterizer knows the bitmap cache and the atlas knows residency and repacks, and neither
    /// knows the other. Merging here keeps them ignorant of each other, and differencing here is what
    /// makes the numbers rates — the caches themselves are monotonic totals, so a caller that read them
    /// directly would be reading "11 520 hits since boot" and calling it a frame.
    pub(crate) fn glyph_frame(&mut self) -> riode_core::runtime::GlyphCounters {
        let atlas = self.atlas.stats();
        let totals = crate::glyph::GlyphStats {
            atlas_hits: atlas.atlas_hits,
            atlas_inserts: atlas.atlas_inserts,
            atlas_entries: atlas.atlas_entries,
            atlas_pages: atlas.atlas_pages,
            atlas_repacks: atlas.atlas_repacks,
            atlas_upload_bytes: atlas.atlas_upload_bytes,
            ..self.raster.stats()
        };
        let frame = totals.since(self.last_glyph);
        self.last_glyph = totals;
        riode_core::runtime::GlyphCounters::from(frame)
    }
}
