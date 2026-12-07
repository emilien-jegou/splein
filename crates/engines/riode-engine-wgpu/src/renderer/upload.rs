use super::WgpuRenderer;
use super::buffers::write_dirty;

impl WgpuRenderer {
    pub(super) fn upload_vertex_buffers(&mut self) -> usize {
        let mut uploaded = 0;
        if !self.batch.rect_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_rect_cap(&self.gpu.device, self.batch.rect_verts.len() as u64);
            uploaded += write_dirty(
                &self.gpu.queue,
                &self.buffers.vert_buf,
                &mut self.rect_upload_shadow,
                bytemuck::cast_slice(&self.batch.rect_verts),
                grew,
            );
        }
        if !self.batch.glyph_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_glyph_cap(&self.gpu.device, self.batch.glyph_verts.len() as u64);
            uploaded += write_dirty(
                &self.gpu.queue,
                &self.buffers.glyph_buf,
                &mut self.glyph_upload_shadow,
                bytemuck::cast_slice(&self.batch.glyph_verts),
                grew,
            );
        }
        if !self.batch.path_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_path_cap(&self.gpu.device, self.batch.path_verts.len() as u64);
            uploaded += write_dirty(
                &self.gpu.queue,
                &self.buffers.path_buf,
                &mut self.path_upload_shadow,
                bytemuck::cast_slice(&self.batch.path_verts),
                grew,
            );
        }
        if !self.batch.image_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_image_cap(&self.gpu.device, self.batch.image_verts.len() as u64);
            uploaded += write_dirty(
                &self.gpu.queue,
                &self.buffers.image_buf,
                &mut self.image_upload_shadow,
                bytemuck::cast_slice(&self.batch.image_verts),
                grew,
            );
        }
        uploaded
    }
}
