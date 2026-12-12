// Responsibility: The frame's queued cell uploads for one atlas page — the GPU write, in row slices.

use super::*;

impl AtlasPage {
    /// Flushes this page's dirty glyph cells to the GPU.
    ///
    /// One `write_texture` per queued cell, and the row stride is the cell's width in *bytes*: on a
    /// coverage page a texel is one byte, on a colour page four, so the stride is the one number that
    /// differs between the two kinds and it comes from the page rather than from the caller.
    pub(crate) fn flush(&mut self, queue: &wgpu::Queue) {
        let stride = u32::try_from(self.texel()).unwrap_or(1);
        for upload in self.pending.drain(..) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: upload.x,
                        y: upload.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &upload.data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(upload.cw * stride),
                    rows_per_image: Some(upload.ch),
                },
                wgpu::Extent3d {
                    width: upload.cw,
                    height: upload.ch,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}
