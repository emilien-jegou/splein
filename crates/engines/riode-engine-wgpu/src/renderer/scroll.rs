use super::WgpuRenderer;

use super::imports::{texel, Rounding};

struct ScrollCopy {
    src_x: i32,
    src_y: i32,
    dst_x: i32,
    dst_y: i32,
    width: i32,
    height: i32,
    valid: bool,
}

fn scroll_copy(
    shift: &riode_core::render::ScrollShift,
    scale: f32,
    sw: i32,
    sh: i32,
) -> Option<ScrollCopy> {
    // Device-space to pixels, in one rounding pass: the shift rounds to nearest (a
    // move of half a pixel is not a move) while the clip's near edge rounds out and
    // its far edge rounds in, so the copy covers every pixel the clip touches.
    let dx = texel::pixel(shift.delta.x * scale, Rounding::Nearest);
    let dy = texel::pixel(shift.delta.y * scale, Rounding::Nearest);
    let clip_x = texel::pixel(shift.clip.x * scale, Rounding::Floor);
    let clip_y = texel::pixel(shift.clip.y * scale, Rounding::Floor);
    let clip_x1 = texel::pixel((shift.clip.x + shift.clip.width) * scale, Rounding::Ceil);
    let clip_y1 = texel::pixel((shift.clip.y + shift.clip.height) * scale, Rounding::Ceil);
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
    let start_x = (-src_x).max(-dst_x);
    let end_x = copy_w.min(sw - src_x).min(sw - dst_x);
    let start_y = (-src_y).max(-dst_y);
    let end_y = copy_h.min(sh - src_y).min(sh - dst_y);
    let valid = end_x > start_x && end_y > start_y;
    let copy = ScrollCopy {
        src_x: src_x + start_x,
        dst_x: dst_x + start_x,
        src_y: src_y + start_y,
        dst_y: dst_y + start_y,
        width: end_x - start_x,
        height: end_y - start_y,
        valid,
    };
    riode_core::runtime::frame_trace::event(
        "raster.scroll_shift",
        format_args!(
            "clip={:?} delta=({}, {}) src=({}, {}) dst=({}, {}) size={}x{} copy_valid={}",
            shift.clip,
            dx,
            dy,
            copy.src_x,
            copy.src_y,
            copy.dst_x,
            copy.dst_y,
            copy.width.max(0),
            copy.height.max(0),
            valid,
        ),
    );
    Some(copy)
}

/// A scroll copy in the texels wgpu takes: every field a count, none of them negative.
struct CopyTexels {
    source: (u32, u32),
    destination: (u32, u32),
    extent: (u32, u32),
}

/// The copy as texels, or `None` for one that is not a rectangle of a texture.
///
/// `ScrollCopy` is signed because the shift's arithmetic is; the conversion happens
/// once here, where a negative field means the copy never had a size.
fn copy_texels(copy: &ScrollCopy) -> Option<CopyTexels> {
    Some(CopyTexels {
        source: (u32::try_from(copy.src_x).ok()?, u32::try_from(copy.src_y).ok()?),
        destination: (u32::try_from(copy.dst_x).ok()?, u32::try_from(copy.dst_y).ok()?),
        extent: (
            u32::try_from(copy.width).ok()?,
            u32::try_from(copy.height).ok()?,
        ),
    })
}

fn copy_scroll(
    enc: &mut wgpu::CommandEncoder,
    persistent: &wgpu::Texture,
    scratch: &wgpu::Texture,
    copy: &ScrollCopy,
) {
    let Some(texels) = copy_texels(copy) else {
        return;
    };
    let extent = wgpu::Extent3d {
        width: texels.extent.0,
        height: texels.extent.1,
        depth_or_array_layers: 1,
    };
    enc.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: persistent,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: texels.source.0,
                y: texels.source.1,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: scratch,
            mip_level: 0,
            origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        extent,
    );
    enc.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: scratch,
            mip_level: 0,
            origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: persistent,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: texels.destination.0,
                y: texels.destination.1,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        extent,
    );
}

impl WgpuRenderer {
    /// Apply retained-pixel scroll moves before rendering exposed damage.
    pub fn apply_scroll_shifts(&self, shifts: &[riode_core::render::ScrollShift]) {
        if shifts.is_empty() || self.clear_next {
            return;
        }
        let mut enc = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("riode-scroll-shift"),
            });
        let sw = i32::try_from(self.gpu.target.0).unwrap_or(i32::MAX);
        let sh = i32::try_from(self.gpu.target.1).unwrap_or(i32::MAX);

        for shift in shifts {
            let Some(copy) = scroll_copy(shift, self.scale, sw, sh) else {
                continue;
            };
            if copy.valid {
                copy_scroll(&mut enc, &self.gpu.persistent, &self.scroll_scratch, &copy);
            }
        }
        self.gpu.queue.submit(Some(enc.finish()));
    }
}
