use super::WgpuRenderer;

impl WgpuRenderer {
    /// Apply retained-pixel scroll moves before rendering exposed damage.
    pub fn apply_scroll_shifts(&self, shifts: &[riode::foundation::ScrollShift]) {
        if shifts.is_empty() || self.clear_next {
            return;
        }
        let mut enc = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("riode-scroll-shift"),
            });
        let sw = self.gpu.config.width as i32;
        let sh = self.gpu.config.height as i32;

        for shift in shifts {
            let dx = (shift.delta.x * self.scale).round() as i32;
            let dy = (shift.delta.y * self.scale).round() as i32;
            let clip_x = (shift.clip.x * self.scale).round() as i32;
            let clip_y = (shift.clip.y * self.scale).round() as i32;
            let clip_w = (shift.clip.width * self.scale).round() as i32;
            let clip_h = (shift.clip.height * self.scale).round() as i32;
            let (src_x, dst_x, copy_w) = if dx >= 0 {
                (clip_x, clip_x + dx, clip_w - dx)
            } else {
                (clip_x - dx, clip_x, clip_w + dx)
            };
            let (src_y, dst_y, copy_h) = if dy >= 0 {
                (clip_y, clip_y + dy, clip_h - dy)
            } else {
                (clip_y - dy, clip_y, clip_h + dy)
            };
            let copy_valid = copy_w > 0
                && copy_h > 0
                && src_x >= 0
                && src_y >= 0
                && src_x + copy_w <= sw
                && src_y + copy_h <= sh
                && dst_x >= 0
                && dst_y >= 0
                && dst_x + copy_w <= sw
                && dst_y + copy_h <= sh;

            riode::runtime::frame_trace::event(
                "raster.scroll_shift",
                format_args!(
                    "clip={:?} delta=({}, {}) src=({}, {}) dst=({}, {}) size={}x{} copy_valid={copy_valid}",
                    shift.clip,
                    dx,
                    dy,
                    src_x,
                    src_y,
                    dst_x,
                    dst_y,
                    copy_w.max(0),
                    copy_h.max(0),
                ),
            );
            if copy_valid {
                // Texture-to-texture copies cannot use overlapping source and
                // destination subresources. Stage through a distinct texture.
                enc.copy_texture_to_texture(
                    wgpu::ImageCopyTexture {
                        texture: &self.gpu.persistent,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: src_x as u32,
                            y: src_y as u32,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::ImageCopyTexture {
                        texture: &self.scroll_scratch,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: copy_w as u32,
                        height: copy_h as u32,
                        depth_or_array_layers: 1,
                    },
                );
                enc.copy_texture_to_texture(
                    wgpu::ImageCopyTexture {
                        texture: &self.scroll_scratch,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::ImageCopyTexture {
                        texture: &self.gpu.persistent,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: dst_x as u32,
                            y: dst_y as u32,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: copy_w as u32,
                        height: copy_h as u32,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        self.gpu.queue.submit(Some(enc.finish()));
    }
}
