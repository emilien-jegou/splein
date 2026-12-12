// Responsibility: Multi-page GPU glyph coverage atlas and slot bookkeeping.

use super::imports::*;
use super::raster::GlyphKey;
use super::GlyphStats;
use rustc_hash::FxHashMap;

#[path = "atlas/page.rs"]
pub(crate) mod page;

pub(crate) use page::{AtlasEntry, Coverage};

/// Slots are `(page, glyph key, subpixel phase, quantized scale)`.
pub(crate) type AtlasSlot = (u16, u64, u8, u16);

/// Identity of one slot, without the page it landed on.
///
/// One value rather than three arguments: every lookup and every insert addresses a slot by all
/// three or by none, and the pair `(phase, scale)` is exactly what separates two entries that share a
/// glyph.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SlotKey {
    glyph: GlyphKey,
    phase: u8,
    scale: u16,
}

impl SlotKey {
    pub(crate) fn new(glyph: GlyphKey, phase: u8, scale_q16: u16) -> Self {
        Self {
            glyph,
            phase,
            scale: scale_q16,
        }
    }

    /// The key the pages store cells under.
    fn page_slot(self) -> (u64, u8, u16) {
        (self.glyph.0, self.phase, self.scale)
    }
}

/// Upper bound on retained pages. Each page is a 2048² R8 texture (4 MB).
const MAX_PAGES: usize = 4;

/// Shelf-packed coverage atlas split across lazily allocated pages.
///
/// A page fills up, then a new page is appended. Appending never moves a cell, so multi-page growth
/// does not disturb UVs already baked this frame.
///
/// Repacking *does* move cells — every surviving one — and that is the reason it happens between
/// frames and never during one. Vertices baked earlier in a frame cannot be rewritten, so a repack
/// triggered by a later glyph would leave those UVs addressing whatever moved into their place. The
/// protocol is therefore: a glyph that finds every page full is refused for this frame and *owes* the
/// next one a repack; the next frame repacks before it bakes any UV, bumps the generation (so no
/// chunk replays against the old layout) and re-emits. One frame without that glyph is the bounded
/// fallback; dead UVs on every frame after it are not.
pub(crate) struct GlyphAtlas {
    /// The renderer this atlas books its pages into.
    meter: std::sync::Arc<crate::report::GpuMeter>,
    pages: Vec<page::AtlasPage>,
    /// Glyph slot key -> owning page.
    by_key: FxHashMap<(u64, u8, u16), u16>,
    layout: std::sync::Arc<wgpu::BindGroupLayout>,
    linear: std::sync::Arc<wgpu::Sampler>,
    nearest: std::sync::Arc<wgpu::Sampler>,
    frame: u64,
    gen: u64,
    /// Slot lookups that found the slot live (including the ones `insert` makes to avoid
    /// re-uploading a cell it already holds).
    hits: u64,
    /// Coverage bitmaps written into a page.
    inserts: u64,
    /// Times the newest page was repacked, always between frames.
    repacks: u64,
    /// Glyphs refused residency because every page was full while a frame was baking UVs. Counted
    /// rather than dropped silently; the frame they were refused on simply lacks them.
    refused: u64,
    /// A repack is owed to the next frame: a glyph was refused this frame.
    needs_repack: bool,
    /// A repack ran and freed nothing, so the working set genuinely does not fit in `MAX_PAGES`
    /// pages. Frames stop scheduling repacks that cannot help, and the refusal is reported once
    /// instead of once per frame.
    saturated: bool,
    /// Coverage bytes queued for this frame's flush.
    upload_bytes: u64,
}

impl GlyphAtlas {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: std::sync::Arc<wgpu::BindGroupLayout>,
        linear: std::sync::Arc<wgpu::Sampler>,
        nearest: std::sync::Arc<wgpu::Sampler>,
        meter: std::sync::Arc<crate::report::GpuMeter>,
    ) -> Self {
        let mut atlas = Self {
            meter,
            pages: Vec::new(),
            by_key: FxHashMap::default(),
            layout,
            linear,
            nearest,
            frame: 0,
            gen: 0,
            hits: 0,
            inserts: 0,
            repacks: 0,
            refused: 0,
            needs_repack: false,
            saturated: false,
            upload_bytes: 0,
        };
        atlas.push_page(device, super::Ink::Mask);
        atlas
    }

    fn push_page(&mut self, device: &wgpu::Device, ink: super::Ink) {
        let index = counts::small(self.pages.len());
        self.pages.push(page::AtlasPage::new(page::NewPage {
            meter: &self.meter,
            device,
            index,
            ink,
            layout: &self.layout,
            linear: &self.linear,
            nearest: &self.nearest,
        }));
    }

    /// Atlas content generation: bumped on every repack. Cached vertex
    /// ranges holding UVs are only replayable at the generation they were
    /// emitted against.
    pub(crate) fn generation(&self) -> u64 {
        self.gen
    }

    /// The page an index names, or `None` when this atlas holds no such page.
    ///
    /// Pages are only ever appended (`push_page`), so an index past the end names a page that was
    /// never created — a corrupted vertex range or slot, not a transient miss. The caller decides
    /// what to do with it; the atlas no longer answers with page 0, which rendered one page's
    /// coverage where another was meant and looked like a shaping bug.
    pub(crate) fn page(&self, index: u16) -> Option<&page::AtlasPage> {
        self.pages.get(index as usize)
    }

    /// GPU bytes held by every page texture (one level, coverage only).
    #[must_use]
    pub(crate) fn gpu_memory_report(&self) -> crate::report::GpuMemoryReport {
        crate::report::GpuMemoryReport {
            allocated_bytes: self.pages.iter().map(page::AtlasPage::bytes).sum(),
            texture_objects: self.pages.len(),
            ..crate::report::GpuMemoryReport::default()
        }
    }

    /// Advances the LRU clock, and pays any repack the last frame owed.
    ///
    /// Call once per frame, before anything emits: the repack moves cells, so it has to land before
    /// the first UV of the frame is baked, not after.
    pub(crate) fn next_frame(&mut self, queue: &wgpu::Queue) {
        self.frame += 1;
        if self.needs_repack {
            self.needs_repack = false;
            self.repack_newest(queue);
        }
    }

    /// Repacks the newest page and invalidates every replay against the old layout.
    ///
    /// A repack that reclaims nothing means the live set does not fit: relocating the same cells
    /// again would cost a generation bump and a full re-emit per frame for no space, so the atlas
    /// reports saturation once and stops scheduling them.
    fn repack_newest(&mut self, queue: &wgpu::Queue) {
        let index = self.pages.len().saturating_sub(1);
        let Some(page) = self.pages.get_mut(index) else {
            return;
        };
        let dropped = page.repack(queue, self.frame);
        let reclaimed = !dropped.is_empty();
        for slot in dropped {
            self.by_key.remove(&slot);
        }
        self.gen += 1;
        self.repacks += 1;
        if !reclaimed && !self.saturated {
            self.saturated = true;
            tracing::warn!(
                pages = self.pages.len(),
                keys = self.by_key.len(),
                "glyph atlas is saturated: the visible glyph set does not fit its pages, so a \
                 glyph that finds them full is refused until its neighbours go stale"
            );
        }
    }

    /// Glyphs refused residency because every page was full while a frame was baking UVs.
    ///
    /// Not in the frame report: it is a correctness counter, read by the probes that force the
    /// atlas full, and the saturation warning is the operator-facing half.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn refused(&self) -> u64 {
        self.refused
    }

    /// Refreshes a slot's LRU clock without re-reading it. Used when a cached
    /// chunk replays glyph vertices: the atlas never sees `get`, so without
    /// this continuously visible text is dropped by a later repack.
    pub(crate) fn touch(&mut self, slot: AtlasSlot) {
        let Some(page) = self.pages.get_mut(slot.0 as usize) else {
            return;
        };
        page.touch((slot.1, slot.2, slot.3), self.frame);
    }

    pub(crate) fn get(&mut self, slot: SlotKey) -> Option<AtlasEntry> {
        let page = *self.by_key.get(&slot.page_slot())?;
        let entry = self.pages.get_mut(page as usize)?.get(slot.page_slot(), self.frame)?;
        self.hits += 1;
        Some(entry)
    }

    /// The atlas half of a frame's glyph counts; the bitmap half stays at `Default`.
    ///
    /// `entries` and `pages` are occupancy at report time rather than per-frame counts — the gate
    /// `roadmap/architecture-text.md` Phase 0 writes asks for both, because a hit rate means
    /// nothing without knowing how much of an atlas it was earned against.
    pub(crate) fn stats(&self) -> GlyphStats {
        GlyphStats {
            atlas_hits: self.hits,
            atlas_inserts: self.inserts,
            atlas_entries: self.by_key.len() as u64,
            atlas_pages: self.pages.len() as u64,
            atlas_repacks: self.repacks,
            atlas_upload_bytes: self.upload_bytes,
            ..GlyphStats::default()
        }
    }

    /// Flushes every page's dirty cells accumulated this frame.
    pub(crate) fn flush(&mut self, queue: &wgpu::Queue) {
        for page in &mut self.pages {
            page.flush(queue);
        }
    }

    /// Inserts a glyph bitmap, queueing it for the frame's flush.
    ///
    /// The page is chosen by kind first and space second: a colour picture only ever lands in a colour
    /// page, because the shelf arithmetic and the upload stride are the texel size and a page is one
    /// kind for its life. Coverage keeps its old rule — the newest page that fits — so nothing about
    /// the coverage path moves.
    pub(crate) fn insert(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        slot: SlotKey,
        coverage: &Coverage<'_>,
    ) -> Option<AtlasEntry> {
        let (w, h) = (coverage.w, coverage.h);
        if w == 0 || h == 0 {
            return None;
        }
        if let Some(e) = self.get(slot) {
            return Some(e);
        }
        let ink = coverage.ink;
        let index = match self
            .pages
            .iter()
            .rposition(|page| page.ink() == ink && page.fits(w, h))
        {
            Some(index) => index,
            None if self.pages.len() < MAX_PAGES => {
                self.push_page(device, ink);
                self.pages.len() - 1
            }
            None => {
                // Every page is full. A repack here would move cells whose UVs are already baked
                // into vertices this frame emitted, and nothing can rewrite those — so the repack
                // is owed to the next frame, which pays it before baking anything, and this glyph
                // is refused now. See the type's contract.
                self.refused += 1;
                self.needs_repack = !self.saturated;
                return None;
            }
        };
        let entry = self.pages[index].insert(queue, slot.page_slot(), coverage, self.frame)?;
        self.inserts += 1;
        self.upload_bytes += u64::from(w) * u64::from(h);
        self.by_key.insert(slot.page_slot(), counts::small(index));
        Some(entry)
    }
}

#[cfg(test)]
#[path = "atlas_tests.rs"]
mod tests;
