// Single responsibility: the glyph rasterizer stack — analytic exact
// coverage, the bitmap cache, and the swash-backed entry points. Pure
// pixel production from `GlyphRun` data; the shaping stack lives upstream
// in `riode-primitives`.
mod imports {
    pub(super) use crate::counts;
    pub(super) use crate::texel::{self, Rounding};
}

pub(crate) mod analytic;
pub(crate) mod atlas;
pub(crate) mod glyph_cache;
pub(crate) mod raster;

pub(crate) use raster::{quantize_raster_scale, quantize_y, GlyphBitmap};

/// What a rasterized glyph's bytes mean, which is what decides where they can be uploaded and how they
/// are sampled.
///
/// A face can answer two ways for the same codepoint: grayscale coverage from an outline (or from a
/// monochrome bitmap strike), and a colour picture from a COLR paint graph or a colour bitmap strike
/// (CBDT/sbix, which is what Noto Color Emoji ships). The two need different pages, different
/// shaders and different blends, so the kind travels with the bitmap rather than being inferred from
/// its length: a 4×1 colour pixel is the same 16 bytes as 4×4 coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ink {
    /// One byte per texel: coverage, multiplied by the run's colour at draw time.
    Mask,
    /// Four bytes per texel: straight-alpha RGBA, sampled as it is and only opacity-scaled.
    Colour,
}

impl Ink {
    /// Bytes one texel costs, which is the whole difference between the two page formats.
    pub(crate) fn texel_bytes(self) -> usize {
        match self {
            Self::Mask => 1,
            Self::Colour => 4,
        }
    }

    /// The texture format a page of this kind is allocated with.
    ///
    /// Coverage is a linear scalar and is stored raw (`R8Unorm`). A colour picture's bytes are
    /// sRGB-encoded, so the page is `Rgba8UnormSrgb`: the sampler decodes on read, the shader emits
    /// linear light, and blending stays where every other scene pipeline does it.
    pub(crate) fn page_format(self) -> wgpu::TextureFormat {
        match self {
            Self::Mask => wgpu::TextureFormat::R8Unorm,
            Self::Colour => wgpu::TextureFormat::Rgba8UnormSrgb,
        }
    }
}

/// What the glyph path did in one frame: the caches it consulted and the work it did.
///
/// One vocabulary for both halves. Each owner fills what it knows and leaves the rest at
/// `Default`, so the frame merges two of them instead of carrying two parallel shapes
/// (`roadmap/architecture-text.md` Phase 0 asks for exactly these numbers, and Phase 2 and
/// Phase 3 are decided by them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GlyphStats {
    /// CPU bitmap cache lookups that found the glyph at the requested phase.
    pub(crate) bitmap_hits: u64,
    /// Lookups that did not, and went on to rasterize or to the atlas.
    pub(crate) bitmap_misses: u64,
    /// Bitmaps held at report time.
    pub(crate) bitmap_entries: u64,
    /// Bytes those bitmaps occupy against the adaptive cap.
    pub(crate) bitmap_bytes: u64,
    /// Bitmaps evicted to stay under the cap.
    pub(crate) bitmap_evictions: u64,
    /// Atlas slot lookups that found the slot live.
    pub(crate) atlas_hits: u64,
    /// Coverage bitmaps written into a page.
    pub(crate) atlas_inserts: u64,
    /// Slots the atlas holds, across every page.
    pub(crate) atlas_entries: u64,
    /// Pages allocated; each 2048² R8 is 4 MB.
    pub(crate) atlas_pages: u64,
    /// Times every page was full and the newest one was repacked — the generation bump that
    /// invalidates every cached glyph vertex.
    pub(crate) atlas_repacks: u64,
    /// Coverage bytes queued for upload to the atlas this frame.
    pub(crate) atlas_upload_bytes: u64,
    /// Glyphs dropped because their pixels are a colour image the coverage atlas cannot hold.
    pub(crate) colour_glyphs: u64,
}

impl GlyphStats {
    /// This frame's work, given the totals the previous frame left behind.
    ///
    /// The counters underneath are monotonic, so a rate has to be differenced; the occupancy fields
    /// (`bitmap_entries`, `bitmap_bytes`, `atlas_entries`, `atlas_pages`) are states and are copied
    /// through, because "how many slots does the atlas hold" has no per-frame meaning.
    pub(crate) fn since(self, previous: Self) -> Self {
        Self {
            bitmap_hits: self.bitmap_hits.saturating_sub(previous.bitmap_hits),
            bitmap_misses: self.bitmap_misses.saturating_sub(previous.bitmap_misses),
            bitmap_evictions: self.bitmap_evictions.saturating_sub(previous.bitmap_evictions),
            atlas_hits: self.atlas_hits.saturating_sub(previous.atlas_hits),
            atlas_inserts: self.atlas_inserts.saturating_sub(previous.atlas_inserts),
            atlas_repacks: self.atlas_repacks.saturating_sub(previous.atlas_repacks),
            atlas_upload_bytes: self
                .atlas_upload_bytes
                .saturating_sub(previous.atlas_upload_bytes),
            colour_glyphs: self.colour_glyphs.saturating_sub(previous.colour_glyphs),
            ..self
        }
    }
}

impl From<GlyphStats> for riode_core::runtime::GlyphCounters {
    fn from(stats: GlyphStats) -> Self {
        Self {
            bitmap_hits: stats.bitmap_hits,
            bitmap_misses: stats.bitmap_misses,
            bitmap_entries: stats.bitmap_entries,
            bitmap_bytes: stats.bitmap_bytes,
            bitmap_evictions: stats.bitmap_evictions,
            atlas_hits: stats.atlas_hits,
            atlas_inserts: stats.atlas_inserts,
            atlas_entries: stats.atlas_entries,
            atlas_pages: stats.atlas_pages,
            atlas_repacks: stats.atlas_repacks,
            atlas_upload_bytes: stats.atlas_upload_bytes,
            colour_glyphs: stats.colour_glyphs,
        }
    }
}
