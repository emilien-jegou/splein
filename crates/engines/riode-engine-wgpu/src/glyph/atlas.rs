// Single responsibility: GPU glyph atlas with plain alpha coverage (R8, gpui-style).
// Exact coverage bitmap from the analytic rasterizer -- no distance transform approximation.
// 4x less memory than MSDF (1 byte/px vs 4), enabling more subpixel variants.

use super::raster::GlyphKey;
use rustc_hash::FxHashMap;

/// UV rect in atlas (0..1), inset to the inner bitmap (gutter excluded).
#[derive(Copy, Clone)]
pub(crate) struct AtlasEntry {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub w: u32,
    pub h: u32,
}

const ATLAS_SIZE: u32 = 2048;
/// Transparent gutter around every cell so linear taps at borders read
/// replicated edge texels instead of neighbor glyphs.
const GUTTER: u32 = 2;
/// Entries unused for this many frames are dropped on repack.
const STALE_FRAMES: u64 = 120;

struct Cell {
    entry: AtlasEntry,
    /// Retained coverage bytes (without gutter) for repack re-upload.
    /// 1 channel (R), so 1 byte per pixel.
    data: Vec<u8>,
    last_used: u64,
}

#[derive(Copy, Clone)]
struct Cursor {
    x: u32,
    y: u32,
    row_h: u32,
}

/// Atlas slot key: glyph key + subpixel phase + quantized raster scale.
/// Scaled coverage lives in distinct slots so 1x and 2x never share texels.
pub(crate) type AtlasSlot = (u64, u8, u16);

/// One dirty atlas cell waiting for the frame's single GPU upload flush.
struct PendingUpload {
    x: u32,
    y: u32,
    cw: u32,
    ch: u32,
    data: Vec<u8>,
}

/// Shelf-packed coverage atlas over R8Unorm (1 channel, gpui-style).
///
/// Stores the exact alpha coverage bitmap from the analytic rasterizer.
/// No distance transform -- the raw per-pixel coverage (0-255) is stored directly.
/// Shader simply multiplies vertex alpha by the sampled coverage value.
///
/// Incremental uploads are batched into a pending queue and flushed right
/// before the render pass. Repack drops stale cells and re-uploads survivors
/// in a single 2048x2048 write.
pub(crate) struct GlyphAtlas {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    /// GPU byte booking for the atlas texture above (see `crate::report`).
    gpu: crate::report::GpuAllocation,
    map: FxHashMap<AtlasSlot, Cell>,
    cursor: Cursor,
    pending: Vec<PendingUpload>,
    staging: Vec<u8>,
    frame: u64,
    gen: u64,
}

impl GlyphAtlas {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("riode-wgpu-coverage-glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            texture,
            gpu: crate::report::GpuAllocation::texture(crate::report::texture_bytes(
                ATLAS_SIZE,
                ATLAS_SIZE,
                wgpu::TextureFormat::R8Unorm,
            )),
            map: FxHashMap::default(),
            cursor: Cursor {
                x: 0,
                y: 0,
                row_h: 0,
            },
            pending: Vec::new(),
            staging: Vec::new(),
            frame: 0,
            gen: 0,
        }
    }

    /// Atlas content generation: bumped on every repack. Cached vertex
    /// ranges holding UVs are only replayable at the generation they were
    /// emitted against.
    pub(crate) fn generation(&self) -> u64 {
        self.gen
    }

    /// GPU bytes held by the atlas texture (one level, coverage only).
    #[must_use]
    pub(crate) fn gpu_memory_report(&self) -> crate::report::GpuMemoryReport {
        crate::report::GpuMemoryReport {
            allocated_bytes: self.gpu.bytes(),
            texture_objects: 1,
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
        if let Some(cell) = self.map.get_mut(&slot) {
            cell.last_used = self.frame;
        }
    }

    pub(crate) fn get(&mut self, key: GlyphKey, phase: u8, scale_q16: u16) -> Option<AtlasEntry> {
        let f = self.frame;
        self.map.get_mut(&(key.0, phase, scale_q16)).map(|c| {
            c.last_used = f;
            c.entry
        })
    }

    /// Non-mutating probe: where would a w×h bitmap go?
    fn probe(&self, w: u32, h: u32) -> Option<(u32, u32, Cursor)> {
        let (cw, ch) = (w + 2 * GUTTER, h + 2 * GUTTER);
        if cw > ATLAS_SIZE || ch > ATLAS_SIZE {
            return None;
        }
        let mut cur = self.cursor;
        if cur.x + cw > ATLAS_SIZE {
            cur.y += cur.row_h;
            cur.x = 0;
            cur.row_h = 0;
        }
        if cur.y + ch > ATLAS_SIZE {
            return None;
        }
        let pos = (cur.x, cur.y);
        cur.x += cw;
        cur.row_h = cur.row_h.max(ch);
        Some((pos.0, pos.1, cur))
    }

    /// Pads raw `w × h` coverage into a guttered `(w+2G) × (h+2G)` cell,
    /// replicating edge texels outward.
    fn gutter(w: u32, h: u32, data: &[u8]) -> Vec<u8> {
        let (cw, ch) = ((w + 2 * GUTTER) as usize, (h + 2 * GUTTER) as usize);
        let mut padded = vec![0u8; cw * ch];
        for row in 0..ch {
            let sy = ((row as u32).saturating_sub(GUTTER)).min(h.saturating_sub(1));
            for col in 0..cw {
                let sx = ((col as u32).saturating_sub(GUTTER)).min(w.saturating_sub(1));
                let src_idx = (sy * w + sx) as usize;
                let dst_idx = row * cw + col;
                if src_idx < data.len() {
                    padded[dst_idx] = data[src_idx];
                }
            }
        }
        padded
    }

    fn entry_for(x: u32, y: u32, w: u32, h: u32) -> AtlasEntry {
        let s = ATLAS_SIZE as f32;
        let (ix0, iy0) = (x + GUTTER, y + GUTTER);
        AtlasEntry {
            u0: ix0 as f32 / s,
            v0: iy0 as f32 / s,
            u1: (ix0 + w) as f32 / s,
            v1: (iy0 + h) as f32 / s,
            w,
            h,
        }
    }

    /// Flushes all dirty glyph cells accumulated this frame to the GPU.
    pub(crate) fn flush(&mut self, queue: &wgpu::Queue) {
        if self.pending.is_empty() {
            return;
        }
        for u in self.pending.drain(..) {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: u.x,
                        y: u.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &u.data,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(u.cw),
                    rows_per_image: Some(u.ch),
                },
                wgpu::Extent3d {
                    width: u.cw,
                    height: u.ch,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Drops stale cells and re-uploads survivors into a fresh shelf,
    /// issued in ONE single 2048x2048 whole-atlas texture upload.
    fn repack(&mut self, queue: &wgpu::Queue) {
        self.flush(queue);
        let now = self.frame;
        let live: Vec<(AtlasSlot, Vec<u8>, u32, u32)> = self
            .map
            .iter()
            .filter(|(_, c)| now.saturating_sub(c.last_used) < STALE_FRAMES)
            .map(|(k, c)| (*k, c.data.clone(), c.entry.w, c.entry.h))
            .collect();
        let dropped = self.map.len().saturating_sub(live.len());
        self.map.clear();
        self.cursor = Cursor {
            x: 0,
            y: 0,
            row_h: 0,
        };

        // 2048x2048 R8 image is exactly 4MB; row pitch 2048 is 256-aligned.
        self.staging.clear();
        self.staging.resize((ATLAS_SIZE * ATLAS_SIZE) as usize, 0);

        for (k, data, w, h) in live {
            if let Some((x, y, cur)) = self.probe(w, h) {
                self.cursor = cur;
                let guttered = Self::gutter(w, h, &data);
                let cw = w + 2 * GUTTER;
                let ch = h + 2 * GUTTER;
                for row in 0..ch {
                    let src = (row * cw) as usize;
                    let dst = ((y + row) * ATLAS_SIZE + x) as usize;
                    self.staging[dst..dst + cw as usize]
                        .copy_from_slice(&guttered[src..src + cw as usize]);
                }
                self.map.insert(
                    k,
                    Cell {
                        entry: Self::entry_for(x, y, w, h),
                        data,
                        last_used: now,
                    },
                );
            }
        }

        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.staging,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
        );

        tracing::debug!(dropped, live = self.map.len(), "atlas repack");
        self.gen += 1;
    }

    /// Inserts a coverage bitmap, queueing it for the frame's flush.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert(
        &mut self,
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
        let (x, y, cur) = match self.probe(w, h) {
            Some(p) => p,
            None => {
                self.repack(queue);
                self.probe(w, h)?
            }
        };
        self.cursor = cur;
        let entry = Self::entry_for(x, y, w, h);
        self.pending.push(PendingUpload {
            x,
            y,
            cw: w + 2 * GUTTER,
            ch: h + 2 * GUTTER,
            data: Self::gutter(w, h, data),
        });
        self.map.insert(
            (key.0, phase, scale_q16),
            Cell {
                entry,
                data: data.to_vec(),
                last_used: self.frame,
            },
        );
        Some(entry)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_from_coverage(
        &mut self,
        queue: &wgpu::Queue,
        key: GlyphKey,
        phase: u8,
        scale_q16: u16,
        w: u32,
        h: u32,
        coverage: &[u8],
    ) -> Option<AtlasEntry> {
        self.insert(queue, key, phase, scale_q16, w, h, coverage)
    }
}
