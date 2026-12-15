// Single responsibility: Dynamic vertex, glyph, image, and uniform ring buffers.

use std::cell::{Cell, RefCell};

#[path = "buffers/staging.rs"]
mod staging;

#[path = "buffers/uniforms.rs"]
mod uniforms;

#[path = "buffers/dirty.rs"]
mod dirty;

pub(crate) use dirty::{write_dirty, write_prefix};

/// The usage both material rings are created with, here and when they grow.
///
/// One constant because the two call sites drifted: the grown buffer declared `STORAGE` and the
/// initial one did not, so whether an instanced draw could bind its slots as an array depended on
/// whether some earlier frame had made the rings grow. It fails at bind-group creation, not at the
/// draw, so the symptom is a panic in a frame that did nothing unusual.
pub(crate) const MATERIAL_RING_USAGE: wgpu::BufferUsages = wgpu::BufferUsages::UNIFORM
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);

pub(crate) use uniforms::{RingFull, UniformSlot};

#[path = "buffers/grow.rs"]
mod grow;

use super::imports::*;

fn warn_ring_overflow(what: &str, cap: u64) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            ring = what,
            cap,
            "riode-wgpu: dynamic uniform ring exhausted; skipping further material draws this frame"
        );
    }
}

fn make_buffer(
    device: &wgpu::Device,
    label: &str,
    bytes: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.max(256),
        usage,
        mapped_at_creation: false,
    })
}

/// Dynamic GPU buffers for batch geometry and dynamic material uniform streams.
pub(crate) struct StagingBuffers {
    /// Stable allocation: cached material/effect bind groups hold this buffer.
    pub ortho_buf: wgpu::Buffer,
    pub ortho_bg: wgpu::BindGroup,
    ortho_cursor: Cell<u32>,
    ortho_shadow: RefCell<Vec<u8>>,
    /// What the ortho buffer already holds, so a slot that did not change is not rewritten.
    ortho_uploaded: RefCell<Vec<u8>>,
    pub src_origin_buf: wgpu::Buffer,
    src_origin_cursor: Cell<u32>,
    src_origin_shadow: RefCell<Vec<u8>>,
    src_origin_uploaded: RefCell<Vec<u8>>,
    pub vert_buf: wgpu::Buffer,
    pub vert_cap: u64,
    pub glyph_buf: wgpu::Buffer,
    pub glyph_cap: u64,
    pub image_buf: wgpu::Buffer,
    pub path_buf: wgpu::Buffer,
    pub path_cap: u64,
    pub image_cap: u64,
    // Dynamic uniform streaming buffers for material execution.
    pub material_geo_buf: wgpu::Buffer,
    pub material_geo_cap: u64,
    pub material_geo_cursor: Cell<u32>,
    pub material_uniform_buf: wgpu::Buffer,
    pub material_uniform_cap: u64,
    pub material_uniform_cursor: Cell<u32>,
    material_geo_shadow: RefCell<Vec<u8>>,
    material_geo_uploaded: RefCell<Vec<u8>>,
    material_uniform_shadow: RefCell<Vec<u8>>,
    material_uniform_uploaded: RefCell<Vec<u8>>,
    /// The renderer these buffers book into.
    meter: std::sync::Arc<crate::report::GpuMeter>,
    /// GPU byte booking for all buffers above.
    _gpu: GpuAllocation,
}

impl StagingBuffers {
    pub(crate) fn new(
        device: &wgpu::Device,
        ortho_layout: &wgpu::BindGroupLayout,
        meter: std::sync::Arc<crate::report::GpuMeter>,
    ) -> Self {
        let (ortho_buf, ortho_bg) = Self::create_ortho(device, ortho_layout);
        let vert_cap = 4096u64;
        let glyph_cap = 4096u64;
        let path_cap = 512u64;
        let image_cap = 512u64;
        let material_geo_cap = 65536u64;
        let material_uniform_cap = 65536u64;

        let vert_buf = make_buffer(
            device,
            "riode-wgpu-verts",
            vert_cap * size_of::<RectVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let glyph_buf = make_buffer(
            device,
            "riode-wgpu-glyphs",
            glyph_cap * size_of::<GlyphVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let path_buf = make_buffer(
            device,
            "riode-wgpu-paths",
            path_cap * size_of::<RectVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let image_buf = make_buffer(
            device,
            "riode-wgpu-images",
            image_cap * size_of::<ImageVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        // Both rings are `STORAGE` as well as `UNIFORM` from birth: an instanced draw reads its
        // slots as arrays, and the grown buffers below always declared it — so a frame that batched
        // before its rings had ever grown was binding a UNIFORM-only buffer as storage, which wgpu
        // rejects at bind-group creation rather than at draw.
        let material_geo_buf = make_buffer(
            device,
            "riode-wgpu-material-geo-ring",
            material_geo_cap,
            MATERIAL_RING_USAGE,
        );
        let material_uniform_buf = make_buffer(
            device,
            "riode-wgpu-material-uniform-ring",
            material_uniform_cap,
            MATERIAL_RING_USAGE,
        );

        Self {
            meter: std::sync::Arc::clone(&meter),
            ortho_buf,
            ortho_bg,
            ortho_cursor: Cell::new(0),
            ortho_shadow: RefCell::new(vec![0; 256 * 1024]),
            ortho_uploaded: RefCell::new(Vec::new()),
            src_origin_buf: make_buffer(
                device,
                "riode-wgpu-src-origin-ring",
                256 * 1024,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            src_origin_cursor: Cell::new(0),
            src_origin_shadow: RefCell::new(vec![0; 256 * 1024]),
            src_origin_uploaded: RefCell::new(Vec::new()),
            vert_buf,
            vert_cap,
            glyph_buf,
            glyph_cap,
            image_buf,
            path_buf,
            path_cap,
            image_cap,
            material_geo_buf,
            material_geo_cap,
            material_geo_cursor: Cell::new(0),
            material_uniform_buf,
            material_uniform_cap,
            material_uniform_cursor: Cell::new(0),
            material_geo_shadow: RefCell::new(vec![0; counts::as_len(material_geo_cap)]),
            material_geo_uploaded: RefCell::new(Vec::new()),
            material_uniform_shadow: RefCell::new(vec![0; counts::as_len(material_uniform_cap)]),
            material_uniform_uploaded: RefCell::new(Vec::new()),
            _gpu: GpuAllocation::buffer(
                &meter,
                (vert_cap * size_of::<RectVertex>() as u64).max(256)
                    + (glyph_cap * size_of::<GlyphVertex>() as u64).max(256)
                    + (path_cap * size_of::<RectVertex>() as u64).max(256)
                    + (image_cap * size_of::<ImageVertex>() as u64).max(256)
                    + material_geo_cap.max(256)
                    + material_uniform_cap.max(256),
            ),
        }
    }

    /// Re-books the buffers' total after a capacity change. The `_gpu` token is
    /// the renderer's running total, so it must be replaced, never added to.
    fn rebook(&mut self) {
        let bytes = (self.vert_cap * size_of::<RectVertex>() as u64).max(256)
            + (self.glyph_cap * size_of::<GlyphVertex>() as u64).max(256)
            + (self.path_cap * size_of::<RectVertex>() as u64).max(256)
            + (self.image_cap * size_of::<ImageVertex>() as u64).max(256)
            + self.material_geo_cap.max(256)
            + self.material_uniform_cap.max(256);
        self._gpu = GpuAllocation::buffer(&self.meter, bytes);
    }

    /// GPU bytes held by the geometry and uniform buffers (the small ortho
    /// buffer excluded: it is a few hundred bytes and created inline).
    #[must_use]
    pub(crate) fn gpu_memory_report(&self) -> GpuMemoryReport {
        GpuMemoryReport {
            allocated_bytes: self._gpu.bytes(),
            buffer_objects: 5,
            ..GpuMemoryReport::default()
        }
    }
}
