// Responsibility: Multi-page GPU glyph coverage atlas and slot bookkeeping.

use super::imports::*;
use super::raster::GlyphKey;
use super::GlyphStats;
use rustc_hash::FxHashMap;

#[path = "atlas/page.rs"]
pub(crate) mod page;

pub(crate) use page::AtlasEntry;

/// Slots are `(page, glyph key, subpixel phase, quantized scale)`.
pub(crate) type AtlasSlot = (u16, u64, u8, u16);

/// Upper bound on retained pages. Each page is a 2048² R8 texture (4 MB).
const MAX_PAGES: usize = 4;

/// Shelf-packed coverage atlas split across lazily allocated pages.
///
/// A page fills up, then a new page is appended; only when every page is full
/// does the newest page repack. Existing pages keep their UVs, so multi-page
/// growth does not disturb cached glyph geometry.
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
    /// Times every page was full and the newest one was repacked.
    repacks: u64,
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
            upload_bytes: 0,
        };
        atlas.push_page(device);
        atlas
    }

    fn push_page(&mut self, device: &wgpu::Device) {
        let index = counts::small(self.pages.len());
        self.pages.push(page::AtlasPage::new(page::NewPage {
            meter: &self.meter,
            device,
            index,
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

    /// Advances the LRU clock. Call once per frame.
    pub(crate) fn next_frame(&mut self) {
        self.frame += 1;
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

    pub(crate) fn get(&mut self, key: GlyphKey, phase: u8, scale_q16: u16) -> Option<AtlasEntry> {
        let page = *self.by_key.get(&(key.0, phase, scale_q16))?;
        let slot = (key.0, phase, scale_q16);
        let entry = self.pages.get_mut(page as usize)?.get(slot, self.frame)?;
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

    /// Inserts a coverage bitmap, queueing it for the frame's flush.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: GlyphKey,
        phase: u8,
        scale_q16: u16,
        w: u32,
        h: u32,
        data: &[u8],
    ) -> Option<AtlasEntry> {
        if w == 0 || h == 0 {
            return None;
        }
        if let Some(e) = self.get(key, phase, scale_q16) {
            return Some(e);
        }
        let slot = (key.0, phase, scale_q16);
        let index = match self.pages.iter().rposition(|page| page.fits(w, h)) {
            Some(index) => index,
            None if self.pages.len() < MAX_PAGES => {
                self.push_page(device);
                self.pages.len() - 1
            }
            None => {
                // Every page is full: recycle the newest one.
                let index = self.pages.len() - 1;
                for dropped in self.pages[index].repack(queue, self.frame) {
                    self.by_key.remove(&dropped);
                }
                self.gen += 1;
                self.repacks += 1;
                index
            }
        };
        let entry = self.pages[index].insert(queue, slot, w, h, data, self.frame)?;
        self.inserts += 1;
        self.upload_bytes += u64::from(w) * u64::from(h);
        self.by_key.insert(slot, counts::small(index));
        Some(entry)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_from_coverage(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: GlyphKey,
        phase: u8,
        scale_q16: u16,
        w: u32,
        h: u32,
        coverage: &[u8],
    ) -> Option<AtlasEntry> {
        self.insert(device, queue, key, phase, scale_q16, w, h, coverage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test-glyph-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    binding: 0,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    binding: 1,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
    }

    #[test]
    fn full_page_allocates_a_second_page_without_moving_page_zero() {
        pollster::block_on(async {
            let gpu = crate::context::WgpuContext::init_headless(64, 64)
                .await
                .expect("headless WGPU context");
            let linear = Arc::new(
                gpu.device
                    .create_sampler(&wgpu::SamplerDescriptor::default()),
            );
            let nearest = Arc::new(
                gpu.device
                    .create_sampler(&wgpu::SamplerDescriptor::default()),
            );
            let mut atlas =
                GlyphAtlas::new(
                    &gpu.device,
                    Arc::new(layout(&gpu.device)),
                    linear,
                    nearest,
                    Arc::clone(gpu.meter()),
                );
            assert_eq!(atlas.pages.len(), 1);

            // 2040² + gutters nearly fills a 2048² page.
            let big = vec![255u8; 2040 * 2040];
            let first = atlas
                .insert(
                    &gpu.device,
                    &gpu.queue,
                    GlyphKey(1),
                    0,
                    16,
                    2040,
                    2040,
                    &big,
                )
                .expect("first page has room");
            assert_eq!(first.page, 0);

            let small = vec![255u8; 100 * 100];
            let second = atlas
                .insert(
                    &gpu.device,
                    &gpu.queue,
                    GlyphKey(2),
                    0,
                    16,
                    100,
                    100,
                    &small,
                )
                .expect("second page has room");
            assert_eq!(second.page, 1);
            assert_eq!(atlas.pages.len(), 2);

            // The first glyph keeps its page and UVs; the new page did not
            // repack or relocate it.
            let again = atlas.get(GlyphKey(1), 0, 16).expect("still present");
            assert_eq!(again.page, 0);
            assert_eq!((again.u0, again.v0), (first.u0, first.v0));

            atlas.next_frame();
            atlas.touch((1, 2, 0, 16));
            atlas.flush(&gpu.queue);
        });
    }
}
