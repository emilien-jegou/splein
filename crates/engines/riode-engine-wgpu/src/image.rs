// Single responsibility: GPU texture cache for raster images (premultiplied
// RGBA8, sRGB-encoded, CPU box-filtered mip chain).
//
// `ImageSource`'s scene contract is *premultiplied* RGBA8 (matching the
// tiny-skia engine's `Pixmap::from_vec` and vello's internal expectation),
// sRGB-encoded per channel. Textures are plain `Rgba8Unorm` — NOT the sRGB
// format: hardware sRGB decode would apply the transfer curve to the
// premultiplied channels, and decode(rgb*a) != decode(rgb)*a, which darkens
// and grays semi-transparent edges. The shader composites the premultiplied
// bytes as-is on the plain Unorm target (vello-like, no transfer
// handling), blending with PREMULTIPLIED_ALPHA.
//
// Keyed by allocation identity (`Arc::as_ptr` on the pixel buffer), the
// same identity `hash_commands` uses — chunk-cache keys and texture keys
// agree for free. Eviction is LRU by a frame clock; entries held by a
// `CachedChunk` (via `Arc<ImageGpu>`) outlive map eviction, so a replay
// never dangles (re-emission after eviction simply re-uploads).

use riode_core::scene::image::ImageSource;
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// What the modules under this one borrow from outside the folder.
///
/// The rule the workspace enforces: a child file names its siblings, never `crate::`. What a still
/// upload needs — the source type, the texel math, the source pixels held alive — is gathered here.
pub(crate) mod imports {
    pub(crate) use crate::texel::{self, Rounding};
    pub(crate) use riode_core::scene::image::ImageSource;
    pub(crate) use std::sync::Arc;
}


/// Count cap, matching the tiny-skia engine.
const MAX_CACHED_IMAGES: usize = 64;
/// Byte budget for retained textures (source bytes, excluding mip overhead).
const MAX_IMAGE_BYTES: usize = 32 << 20;

/// A retained GPU texture plus its view and prebuilt bind group.
pub(crate) struct ImageGpu {
    /// Kept alive so the wgpu resource outlives map eviction while a
    /// cached chunk still replays draws against the bind group — and, for a
    /// scene image, so a later frame can be written into it.
    pub texture: wgpu::Texture,
    /// Source pixels kept alive so the allocation-identity cache key can
    /// never be reused by a different image while this entry is live
    /// (same guard the tiny-skia engine applies). A scene image has no source
    /// to hold: its identity is the handle, not an allocation.
    _source: Option<Arc<Vec<u8>>>,
    pub bind: wgpu::BindGroup,
    /// Source dimensions (byte budget accounting after eviction).
    pub w: u32,
    pub h: u32,
    /// Allocation-identity key, so a replay can refresh the LRU without
    /// re-looking the image up by source.
    pub key: usize,
    /// Which write of a scene image this texture holds. Unused for a still image, whose identity *is*
    /// its pixels; a scene texture compares it against the handle's to decide whether to upload.
    pub generation: std::sync::atomic::AtomicU64,
    /// GPU byte booking for the texture and its mip chain.
    _gpu: crate::report::GpuAllocation,
}

pub(crate) struct ImageCache {
    map: FxHashMap<usize, Arc<ImageGpu>>,
    /// Textures for mutable handles, keyed by [`SceneImageId`] rather than by an allocation: one
    /// texture for the life of a handle, written into on every frame that arrives.
    scene: FxHashMap<u64, Arc<ImageGpu>>,
    /// The renderer this cache books into.
    meter: Arc<crate::report::GpuMeter>,
    /// Last-use clock per key (stalest evicted, never arbitrary).
    used: FxHashMap<usize, u64>,
    clock: u64,
    bytes: usize,
    /// Uploads since the last `next_frame`: the per-frame number `RendererCounters` reports.
    uploads: u64,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl ImageCache {
    pub(crate) fn new(device: &wgpu::Device, meter: Arc<crate::report::GpuMeter>) -> Self {
        // Structurally identical to the glyph layout (texture + filtering
        // sampler); wgpu compares bind group layouts structurally, so the
        // image pipeline's group 1 accepts these bind groups.
        let layout = crate::pipeline::glyph_bind_layout(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("riode-wgpu-image-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        Self {
            map: FxHashMap::default(),
            scene: FxHashMap::default(),
            used: FxHashMap::default(),
            clock: 0,
            bytes: 0,
            uploads: 0,
            layout,
            sampler,
            meter,
        }
    }

    /// Advances the LRU clock. Call once per frame.
    pub(crate) fn next_frame(&mut self) {
        self.clock += 1;
        self.uploads = 0;
    }

    /// Images uploaded since the last [`Self::next_frame`].
    pub(crate) fn uploads(&self) -> u64 {
        self.uploads
    }

    /// Returns the GPU texture for an image source, uploading (with a full
    /// CPU mip chain) on first use. `None` only for empty images.
    pub(crate) fn get_or_insert(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: &ImageSource,
    ) -> Option<Arc<ImageGpu>> {
        if image.width == 0 || image.height == 0 {
            return None;
        }
        let key = Arc::as_ptr(&image.data) as usize;
        if let Some(hit) = self.map.get(&key) {
            let hit = hit.clone();
            self.used.insert(key, self.clock);
            return Some(hit);
        }
        let _upload_probe = riode_core::runtime::semantic_probe(riode_core::runtime::Marker::GpuUpload);
        while self.map.len() >= MAX_CACHED_IMAGES || self.bytes >= MAX_IMAGE_BYTES {
            let before = self.map.len();
            self.evict_oldest();
            if self.map.len() == before {
                break;
            }
        }
        let gpu = Arc::new(upload(
            UploadTarget {
                device,
                queue,
                layout: &self.layout,
                sampler: &self.sampler,
                meter: &self.meter,
            },
            image,
            key,
        ));
        self.bytes += image.data.len();
        self.uploads += 1;
        self.map.insert(key, gpu.clone());
        self.used.insert(key, self.clock);
        Some(gpu)
    }

    /// GPU bytes held by retained image textures and their mip chains.
    ///
    /// Counts distinct textures: two keys can share one `ImageGpu`.
    #[must_use]
    pub(crate) fn gpu_memory_report(&self) -> crate::report::GpuMemoryReport {
        let mut seen = std::collections::HashSet::new();
        let mut report = crate::report::GpuMemoryReport::default();
        for gpu in self.map.values().chain(self.scene.values()) {
            if !seen.insert(Arc::as_ptr(gpu) as usize) {
                continue;
            }
            report.allocated_bytes =
                report
                    .allocated_bytes
                    .saturating_add(crate::report::mip_chain_bytes(
                        gpu.w,
                        gpu.h,
                        wgpu::TextureFormat::Rgba8Unorm,
                    ));
            report.texture_objects += 1;
        }
        report
    }

    /// Refreshes the LRU clock for a texture held by a replayed chunk.
    pub(crate) fn touch(&mut self, key: usize) {
        if let Some(clock) = self.used.get_mut(&key) {
            *clock = self.clock;
        }
    }

    fn evict_oldest(&mut self) {
        let Some(victim) = self.used.iter().min_by_key(|(_, t)| **t).map(|(k, _)| *k) else {
            return;
        };
        if let Some(old) = self.map.remove(&victim) {
            self.bytes = self
                .bytes
                .saturating_sub(old.w as usize * old.h as usize * 4);
        }
        self.used.remove(&victim);
    }
}

mod scene;
mod upload;
#[path = "image/wrap.rs"]
mod wrap;

pub(crate) use upload::{upload, UploadTarget};

pub(crate) use wrap::Rendered;
