// Responsibility: One shelf-packed glyph texture page — coverage or colour, one page per kind.

use rustc_hash::FxHashMap;

use super::super::Ink;

#[path = "page/shelf.rs"]
pub(crate) mod shelf;

#[path = "page/repack.rs"]
mod repack;

#[path = "page/upload.rs"]
mod upload;
use shelf::{entry_for, gutter, CellRect, ATLAS_SIZE, GUTTER, STALE_FRAMES};

/// UV rect in a page (0..1), inset to the inner bitmap (gutter excluded).
#[derive(Copy, Clone)]
pub(crate) struct AtlasEntry {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub w: u32,
    pub h: u32,
    /// Owning atlas page.
    pub page: u16,
    /// Placement bearings of the cell's bitmap, in raster px: the horizontal offset of its left
    /// edge from the pen, and the vertical offset of its top edge above the baseline.
    ///
    /// Carried on the slot so a caller that finds coverage already resident can build the glyph
    /// quad from the entry alone — without them, residency only saves the upload and the bitmap
    /// cache lookup still has to run to recover where the bitmap sits.
    pub left: i32,
    pub top: i32,
}

/// A glyph bitmap offered to the atlas: its size, the bearings the quad needs, its bytes, and what
/// those bytes are.
///
/// One request rather than six positional arguments, because the bearings and the bitmap are the same
/// fact about one glyph and a caller that passed a size without them could not place it.
pub(crate) struct Coverage<'a> {
    pub w: u32,
    pub h: u32,
    pub left: i32,
    pub top: i32,
    pub data: &'a [u8],
    /// What the bytes are: `Mask` fills a `R8Unorm` page, `Colour` an `Rgba8UnormSrgb` one.
    pub ink: Ink,
}

struct Cell {
    entry: AtlasEntry,
    /// Retained coverage bytes (without gutter) for repack re-upload.
    data: Vec<u8>,
    last_used: u64,
}

#[derive(Copy, Clone)]
struct Cursor {
    x: u32,
    y: u32,
    row_h: u32,
}

/// One dirty cell waiting for the frame's single GPU upload flush.
struct PendingUpload {
    x: u32,
    y: u32,
    cw: u32,
    ch: u32,
    data: Vec<u8>,
}

/// What creating one atlas page needs: the device, the page's index, the three shared
/// bindings, and the ledger the page books into.
pub(crate) struct NewPage<'a> {
    pub meter: &'a std::sync::Arc<crate::report::GpuMeter>,
    pub device: &'a wgpu::Device,
    pub index: u16,
    /// What this page holds. A page is one kind for its whole life: the shelf arithmetic and the
    /// upload stride are the texel size, and a page that changed kind would have to be rebuilt.
    pub ink: Ink,
    pub layout: &'a wgpu::BindGroupLayout,
    pub linear: &'a wgpu::Sampler,
    pub nearest: &'a wgpu::Sampler,
}

pub(crate) struct AtlasPage {
    pub(super) texture: wgpu::Texture,
    /// The page's coverage view, for engines that re-draw atlas pages into
    /// their own targets (the text-shadow blur stage).
    pub(super) view: wgpu::TextureView,
    pub(super) linear_bg: wgpu::BindGroup,
    pub(super) nearest_bg: wgpu::BindGroup,
    gpu: crate::report::GpuAllocation,
    ink: Ink,
    map: FxHashMap<(u64, u8, u16), Cell>,
    cursor: Cursor,
    pending: Vec<PendingUpload>,
    staging: Vec<u8>,
    index: u16,
}

impl AtlasPage {
    /// The bind group a glyph draw binds for this page, sampler chosen by the paint's filter.
    ///
    /// A method on the page rather than `bind_group(page: u16)` on the atlas: the atlas lookup
    /// returns the page or nothing, so a caller cannot ask for coverage of a page it does not hold
    /// — which is what the old `unwrap_or(&self.pages[0])` answered with another page's pixels.
    pub(crate) fn bind_group(&self, linear: bool) -> &wgpu::BindGroup {
        if linear {
            &self.linear_bg
        } else {
            &self.nearest_bg
        }
    }

    /// This page's view, for a pass that re-draws atlas pages into its own target.
    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// What this page holds, which is what the draw picks its shader by.
    pub(crate) fn ink(&self) -> Ink {
        self.ink
    }

    pub(super) fn new(spec: NewPage<'_>) -> Self {
        let NewPage {
            meter,
            device,
            index,
            ink,
            layout,
            linear,
            nearest,
        } = spec;
        let format = ink.page_format();
        let kind = match ink {
            Ink::Mask => "coverage",
            Ink::Colour => "colour",
        };
        let label = format!("riode-wgpu-{kind}-glyph-atlas-{index}");
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&label),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = |label: &str, sampler: &wgpu::Sampler| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        Self {
            linear_bg: bind(&format!("{label}-linear"), linear),
            nearest_bg: bind(&format!("{label}-nearest"), nearest),
            view,
            texture,
            gpu: crate::report::GpuAllocation::texture(
                meter,
                crate::report::texture_bytes(ATLAS_SIZE, ATLAS_SIZE, format),
            ),
            ink,
            map: FxHashMap::default(),
            cursor: Cursor {
                x: 0,
                y: 0,
                row_h: 0,
            },
            pending: Vec::new(),
            staging: Vec::new(),
            index,
        }
    }

    #[must_use]
    pub(super) fn bytes(&self) -> u64 {
        self.gpu.bytes()
    }

    /// Bytes one texel of this page costs.
    fn texel(&self) -> usize {
        self.ink.texel_bytes()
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

    #[must_use]
    pub(super) fn fits(&self, w: u32, h: u32) -> bool {
        self.probe(w, h).is_some()
    }

    pub(super) fn get(&mut self, slot: (u64, u8, u16), frame: u64) -> Option<AtlasEntry> {
        self.map.get_mut(&slot).map(|cell| {
            cell.last_used = frame;
            cell.entry
        })
    }

    pub(super) fn touch(&mut self, slot: (u64, u8, u16), frame: u64) {
        if let Some(cell) = self.map.get_mut(&slot) {
            cell.last_used = frame;
        }
    }

    /// Inserts a coverage bitmap, queueing it for the frame's flush.
    pub(super) fn insert(
        &mut self,
        _queue: &wgpu::Queue,
        slot: (u64, u8, u16),
        coverage: &Coverage<'_>,
        frame: u64,
    ) -> Option<AtlasEntry> {
        let Coverage {
            w,
            h,
            left,
            top,
            data,
            ink,
        } = *coverage;
        debug_assert_eq!(
            ink, self.ink,
            "a bitmap was offered to a page of the other kind: the shelf arithmetic would be wrong"
        );
        let (x, y, cursor) = self.probe(w, h)?;
        self.cursor = cursor;
        let entry = entry_for(
            CellRect {
                page: self.index,
                x,
                y,
                w,
                h,
            },
            (left, top),
        );
        self.pending.push(PendingUpload {
            x,
            y,
            cw: w + 2 * GUTTER,
            ch: h + 2 * GUTTER,
            data: gutter(w, h, data, self.texel()),
        });
        self.map.insert(
            slot,
            Cell {
                entry,
                data: data.to_vec(),
                last_used: frame,
            },
        );
        Some(entry)
    }
}
