use super::WgpuRenderer;

/// Writes changed, 4-byte-aligned spans. Small equal gaps are coalesced to
/// avoid turning scattered vertex changes into excessive queue calls.
fn write_dirty_bytes(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    shadow: &mut Vec<u8>,
    bytes: &[u8],
    force_full: bool,
) -> usize {
    if bytes.is_empty() {
        shadow.clear();
        return 0;
    }
    if force_full || shadow.is_empty() {
        queue.write_buffer(buffer, 0, bytes);
        shadow.clear();
        shadow.extend_from_slice(bytes);
        return bytes.len();
    }

    const COALESCE_GAP: usize = 64;
    // Four-byte diffing thrashed the cache on large vertex buffers; a 16-byte
    // block still satisfies the copy alignment and cuts the comparison loop.
    const BLOCK: usize = 16;
    let mut written = 0;
    let mut start: Option<usize> = None;
    let mut end = 0;
    let mut offset = 0;
    while offset < bytes.len() {
        let next = (offset + BLOCK).min(bytes.len());
        let changed = shadow.get(offset..next) != Some(&bytes[offset..next]);
        if changed {
            if start.is_none() {
                start = Some(offset);
            }
            end = next;
        } else if start.is_some() && offset.saturating_sub(end) > COALESCE_GAP {
            let span_start = start.take().unwrap();
            queue.write_buffer(buffer, span_start as u64, &bytes[span_start..end]);
            written += end - span_start;
        }
        offset = next;
    }
    if let Some(span_start) = start {
        queue.write_buffer(buffer, span_start as u64, &bytes[span_start..end]);
        written += end - span_start;
    }
    shadow.clear();
    shadow.extend_from_slice(bytes);
    written
}

impl WgpuRenderer {
    pub(super) fn upload_vertex_buffers(&mut self) -> usize {
        let mut uploaded = 0;
        if !self.batch.rect_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_rect_cap(&self.gpu.device, self.batch.rect_verts.len() as u64);
            uploaded += write_dirty_bytes(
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
            uploaded += write_dirty_bytes(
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
            uploaded += write_dirty_bytes(
                &self.gpu.queue,
                &self.buffers.path_buf,
                &mut self.path_upload_shadow,
                bytemuck::cast_slice(&self.batch.path_verts),
                grew,
            );
        }
        if !self.batch.path_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_path_cap(&self.gpu.device, self.batch.path_verts.len() as u64);
            uploaded += write_dirty_bytes(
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
            uploaded += write_dirty_bytes(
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
