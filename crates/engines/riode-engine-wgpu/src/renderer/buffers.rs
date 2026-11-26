// Single responsibility: Dynamic vertex, glyph, image, and uniform ring buffers.

use std::cell::{Cell, RefCell};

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

    pub(crate) fn create_ortho(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        w: u32,
        h: u32,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        use wgpu::util::DeviceExt;
        let data = [w.max(1) as f32, h.max(1) as f32, 0.0, 0.0];
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("riode-wgpu-ortho"),
            contents: bytemuck::cast_slice(&data),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-ortho-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        });
        (buf, bg)
    }

    /// Resets dynamic uniform ring offsets at the start of each frame.
    pub(crate) fn reset_material_cursors(&self) {
        self.material_geo_cursor.set(0);
        self.material_uniform_cursor.set(0);
    }

    /// Allocates an offset into the dynamic Geo uniform buffer (aligned to 256 bytes).
    ///
    /// `None` when the frame's draw count exceeds the ring. Callers must skip
    /// the draw: advancing past capacity previously wrote beyond the buffer,
    /// which is a wgpu validation error and drops the whole frame.
    pub(crate) fn alloc_geo_offset(&self) -> Option<u32> {
        let offset = self.material_geo_cursor.get();
        let next = offset.checked_add(256)?;
        if u64::from(next) > self.material_geo_cap {
            warn_ring_overflow("geo", self.material_geo_cap);
            return None;
        }
        self.material_geo_cursor.set(next);
        Some(offset)
    }

    /// Allocates an offset into the dynamic Material uniform buffer (aligned to 256 bytes).
    pub(crate) fn alloc_uniform_offset(&self, size: usize) -> Option<u32> {
        let aligned = (size as u32).div_ceil(256) * 256;
        let offset = self.material_uniform_cursor.get();
        let next = offset.checked_add(aligned)?;
        if u64::from(next) > self.material_uniform_cap {
            warn_ring_overflow("uniform", self.material_uniform_cap);
            return None;
        }
        self.material_uniform_cursor.set(next);
        Some(offset)
    }

    /// Stages geo-uniform bytes; flushed once per frame before submit.
    pub(crate) fn stage_geo(&self, offset: u32, bytes: &[u8]) {
        let mut shadow = self.material_geo_shadow.borrow_mut();
        let start = offset as usize;
        shadow[start..start + bytes.len()].copy_from_slice(bytes);
    }

    /// Stages material-uniform bytes; flushed once per frame before submit.
    pub(crate) fn stage_uniform(&self, offset: u32, bytes: &[u8]) {
        let mut shadow = self.material_uniform_shadow.borrow_mut();
        let start = offset as usize;
        shadow[start..start + bytes.len()].copy_from_slice(bytes);
    }

    /// Uploads the used part of both material rings in one write each.
    pub(crate) fn flush_material(&self, queue: &wgpu::Queue) -> u64 {
        let geo_used = self.material_geo_cursor.get() as usize;
        let uniform_used = self.material_uniform_cursor.get() as usize;
        if geo_used > 0 {
            let shadow = self.material_geo_shadow.borrow();
            queue.write_buffer(&self.material_geo_buf, 0, &shadow[..geo_used]);
        }
        if uniform_used > 0 {
            let shadow = self.material_uniform_shadow.borrow();
            queue.write_buffer(&self.material_uniform_buf, 0, &shadow[..uniform_used]);
        }
        (geo_used + uniform_used) as u64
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
