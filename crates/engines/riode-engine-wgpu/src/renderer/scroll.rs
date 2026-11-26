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
            // Outward-rounded clip: the moved block must cover every touched
            // device pixel; the damage plan padded the exposed strips.
            let clip_x = (shift.clip.x * self.scale).floor() as i32;
            let clip_y = (shift.clip.y * self.scale).floor() as i32;
            let clip_x1 = ((shift.clip.x + shift.clip.width) * self.scale).ceil() as i32;
            let clip_y1 = ((shift.clip.y + shift.clip.height) * self.scale).ceil() as i32;
            let clip_w = clip_x1 - clip_x;
            let clip_h = clip_y1 - clip_y;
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

            // Clip the copy to the target on both source and destination
            // instead of all-or-nothing: a partially offscreen scroll
            // viewport must still move the onscreen portion.
            let mut start_x = 0i32;
            let mut end_x = copy_w;
            start_x = start_x.max(-src_x).max(-dst_x);
            end_x = end_x.min(sw - src_x).min(sw - dst_x);
            let mut start_y = 0i32;
            let mut end_y = copy_h;
            start_y = start_y.max(-src_y).max(-dst_y);
            end_y = end_y.min(sh - src_y).min(sh - dst_y);
            let copy_valid = end_x > start_x && end_y > start_y;
            let (src_x, dst_x, copy_w) = (src_x + start_x, dst_x + start_x, end_x - start_x);
            let (src_y, dst_y, copy_h) = (src_y + start_y, dst_y + start_y, end_y - start_y);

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
