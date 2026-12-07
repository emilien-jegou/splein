// Responsibility: Frame-staged material uniform and geometry ring uploads.

use super::super::buffers::write_prefix;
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

    /// Uploads the used part of both material rings, skipping the bytes each buffer already holds.
    ///
    /// A ring is re-staged from offset zero every frame, so the same slots land at the same offsets
    /// with the same values whenever the frame's content did not change. Writing them again is a
    /// driver call for bytes the GPU already has — measured 2026-12-14 at ~65 us a frame for four
    /// such calls on an idle `workload_baseline`, which is the same argument the vertex buffers'
    /// diffing already rests on.
    pub(crate) fn flush_material(&self, queue: &wgpu::Queue) -> u64 {
        let geo_used = self.material_geo_cursor.get() as usize;
        let uniform_used = self.material_uniform_cursor.get() as usize;
        let mut written = 0;
        if geo_used > 0 {
            let shadow = self.material_geo_shadow.borrow();
            written += write_prefix(
                queue,
                &self.material_geo_buf,
                &mut self.material_geo_uploaded.borrow_mut(),
                &shadow[..geo_used],
            );
        }
        if uniform_used > 0 {
            let shadow = self.material_uniform_shadow.borrow();
            written += write_prefix(
                queue,
                &self.material_uniform_buf,
                &mut self.material_uniform_uploaded.borrow_mut(),
                &shadow[..uniform_used],
            );
        }
        written as u64
    }
}
