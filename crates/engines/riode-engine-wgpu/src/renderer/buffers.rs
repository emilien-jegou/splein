// Single responsibility: Dynamic vertex, glyph, image, and uniform ring buffers.

use std::cell::{Cell, RefCell};

#[path = "buffers/staging.rs"]
mod staging;

#[path = "buffers/uniforms.rs"]
mod uniforms;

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
    pub src_origin_buf: wgpu::Buffer,
    src_origin_cursor: Cell<u32>,
    src_origin_shadow: RefCell<Vec<u8>>,
    pub vert_buf: wgpu::Buffer,
    pub vert_cap: u64,
    pub glyph_buf: wgpu::Buffer,
    pub glyph_cap: u64,
    pub image_buf: wgpu::Buffer,
    pub image_cap: u64,
    // Dynamic uniform streaming buffers for material execution.
    pub material_geo_buf: wgpu::Buffer,
    pub material_geo_cap: u64,
    pub material_geo_cursor: Cell<u32>,
    pub material_uniform_buf: wgpu::Buffer,
    pub material_uniform_cap: u64,
    pub material_uniform_cursor: Cell<u32>,
    material_geo_shadow: RefCell<Vec<u8>>,
    material_uniform_shadow: RefCell<Vec<u8>>,
    /// GPU byte booking for all buffers above.
    _gpu: GpuAllocation,
}

impl StagingBuffers {
    pub(crate) fn new(
        device: &wgpu::Device,
        ortho_layout: &wgpu::BindGroupLayout,
        w: u32,
        h: u32,
    ) -> Self {
        let (ortho_buf, ortho_bg) = Self::create_ortho(device, ortho_layout, w, h);
        let vert_cap = 4096u64;
        let glyph_cap = 4096u64;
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
        let image_buf = make_buffer(
            device,
            "riode-wgpu-images",
            image_cap * size_of::<ImageVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let material_geo_buf = make_buffer(
            device,
            "riode-wgpu-material-geo-ring",
            material_geo_cap,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let material_uniform_buf = make_buffer(
            device,
            "riode-wgpu-material-uniform-ring",
            material_uniform_cap,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );

        Self {
            ortho_buf,
            ortho_bg,
            ortho_cursor: Cell::new(0),
            ortho_shadow: RefCell::new(vec![0; 256 * 1024]),
            src_origin_buf: make_buffer(
                device,
                "riode-wgpu-src-origin-ring",
                256 * 1024,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            src_origin_cursor: Cell::new(0),
            src_origin_shadow: RefCell::new(vec![0; 256 * 1024]),
            vert_buf,
            vert_cap,
            glyph_buf,
            glyph_cap,
            image_buf,
            image_cap,
            material_geo_buf,
            material_geo_cap,
            material_geo_cursor: Cell::new(0),
            material_uniform_buf,
            material_uniform_cap,
            material_uniform_cursor: Cell::new(0),
            material_geo_shadow: RefCell::new(vec![0; material_geo_cap as usize]),
            material_uniform_shadow: RefCell::new(vec![0; material_uniform_cap as usize]),
            _gpu: GpuAllocation::buffer(
                (vert_cap * size_of::<RectVertex>() as u64).max(256)
                    + (glyph_cap * size_of::<GlyphVertex>() as u64).max(256)
                    + (image_cap * size_of::<ImageVertex>() as u64).max(256)
                    + material_geo_cap.max(256)
                    + material_uniform_cap.max(256),
            ),
        }
    }

    /// Re-books the buffers' total after a capacity change. The `_gpu` token
    /// is a running process total, so it must be replaced, never added to.
    fn rebook(&mut self) {
        let bytes = (self.vert_cap * size_of::<RectVertex>() as u64).max(256)
            + (self.glyph_cap * size_of::<GlyphVertex>() as u64).max(256)
            + (self.image_cap * size_of::<ImageVertex>() as u64).max(256)
            + self.material_geo_cap.max(256)
            + self.material_uniform_cap.max(256);
        self._gpu = GpuAllocation::buffer(bytes);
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

    pub(crate) fn ensure_rect_cap(&mut self, device: &wgpu::Device, need: u64) -> bool {
        if need <= self.vert_cap {
            return false;
        }
        let mut cap = self.vert_cap.max(1);
        while cap < need {
            cap *= 2;
        }
        self.vert_buf = make_buffer(
            device,
            "riode-wgpu-verts",
            cap * size_of::<RectVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        self.vert_cap = cap;
        self.rebook();
        true
    }

    pub(crate) fn ensure_glyph_cap(&mut self, device: &wgpu::Device, need: u64) -> bool {
        if need <= self.glyph_cap {
            return false;
        }
        let mut cap = self.glyph_cap.max(1);
        while cap < need {
            cap *= 2;
        }
        self.glyph_buf = make_buffer(
            device,
            "riode-wgpu-glyphs",
            cap * size_of::<GlyphVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        self.glyph_cap = cap;
        self.rebook();
        true
    }

    /// Grows the material rings so a frame of `geo_slots` draws and `uniform_bytes` of
    /// group uniforms fits, and reports whether the buffers were replaced.
    ///
    /// Both rings used to be a fixed 64 KiB -- 256 `ElementGeo` slots and 256 KiB total of
    /// uniforms -- and `alloc_*_offset` returned `None` past that, which the draw paths turn
    /// into "skip this draw". A page with more than 256 material draws therefore lost every
    /// draw after the 256th, silently: the frost panel, the shadow, whatever came last. The
    /// caps exist only because cached material/effect bind groups pin the buffer objects, so
    /// growing has to happen *before* the frame is encoded, and the caller has to drop those
    /// caches -- which is what the `bool` reports.
    pub(crate) fn ensure_material_cap(
        &mut self,
        device: &wgpu::Device,
        geo_slots: u64,
        uniform_bytes: u64,
    ) -> bool {
        let geo_need = geo_slots * 256;
        if geo_need <= self.material_geo_cap && uniform_bytes <= self.material_uniform_cap {
            return false;
        }
        let grown = |cap: u64, need: u64| {
            let mut cap = cap.max(256);
            while cap < need.max(256) {
                cap *= 2;
            }
            cap
        };
        self.material_geo_cap = grown(self.material_geo_cap, geo_need);
        self.material_uniform_cap = grown(self.material_uniform_cap, uniform_bytes);
        self.material_geo_buf = make_buffer(
            device,
            "riode-wgpu-material-geo-ring",
            self.material_geo_cap,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        self.material_uniform_buf = make_buffer(
            device,
            "riode-wgpu-material-uniform-ring",
            self.material_uniform_cap,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        *self.material_geo_shadow.get_mut() = vec![0; self.material_geo_cap as usize];
        *self.material_uniform_shadow.get_mut() = vec![0; self.material_uniform_cap as usize];
        self.rebook();
        true
    }

    pub(crate) fn ensure_image_cap(&mut self, device: &wgpu::Device, need: u64) -> bool {
        if need <= self.image_cap {
            return false;
        }
        let mut cap = self.image_cap.max(1);
        while cap < need {
            cap *= 2;
        }
        self.image_buf = make_buffer(
            device,
            "riode-wgpu-images",
            cap * size_of::<ImageVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        self.image_cap = cap;
        self.rebook();
        true
    }
}
