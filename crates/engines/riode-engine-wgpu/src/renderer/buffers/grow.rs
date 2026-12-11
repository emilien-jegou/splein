// Responsibility: Capacity growth for the dynamic vertex and uniform rings: doubling caps.

use super::super::imports::*;
use super::make_buffer;

impl StagingBuffers {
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
    pub(crate) fn ensure_path_cap(&mut self, device: &wgpu::Device, need: u64) -> bool {
        if need <= self.path_cap {
            return false;
        }
        let mut cap = self.path_cap.max(1);
        while cap < need {
            cap *= 2;
        }
        self.path_buf = make_buffer(
            device,
            "riode-wgpu-paths",
            cap * size_of::<RectVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        self.path_cap = cap;
        self.rebook();
        true
    }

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
        // Both rings are `STORAGE` as well as `UNIFORM`: an instanced draw reads its slots as
        // arrays (`riode_render_contract::Lane::Instances`), and the same bytes have to be
        // bindable the other way. The flag costs nothing when nothing binds them as storage.
        self.material_geo_buf = make_buffer(
            device,
            "riode-wgpu-material-geo-ring",
            self.material_geo_cap,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        self.material_uniform_buf = make_buffer(
            device,
            "riode-wgpu-material-uniform-ring",
            self.material_uniform_cap,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        *self.material_geo_shadow.get_mut() = vec![0; counts::as_len(self.material_geo_cap)];
        *self.material_uniform_shadow.get_mut() = vec![0; counts::as_len(self.material_uniform_cap)];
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
