// Responsibility: Frame-staged material uniform and geometry ring uploads.

use super::StagingBuffers;

impl StagingBuffers {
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
}
