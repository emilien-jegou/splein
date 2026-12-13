// Responsibility: Uploading one still image — the texture, its CPU mip chain, and the bind group.

//! Split from the cache that calls it: `ImageCache` decides *when* a texture is needed, this decides
//! *what* one costs. A still image's whole life is here — one allocation, every mip level written once,
//! one bind group — and nothing in it is asked twice for the same bytes.

use super::imports::*;
use super::ImageGpu;

/// Creates the texture with a full mip chain, uploads every level, and
/// builds the bind group. Mips are a CPU box filter over premultiplied
/// bytes (averaging premultiplied channels is the correct filter order).
pub(crate) struct UploadTarget<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
    pub(crate) layout: &'a wgpu::BindGroupLayout,
    pub(crate) sampler: &'a wgpu::Sampler,
    /// The ledger this texture books into — the cache's, so the total names its owner.
    pub(crate) meter: &'a Arc<crate::report::GpuMeter>,
}

pub(crate) fn upload(target: UploadTarget<'_>, image: &ImageSource, key: usize) -> ImageGpu {
    let UploadTarget {
        device,
        queue,
        layout,
        sampler,
        meter,
    } = target;
    let (w, h) = (image.width, image.height);
    let mip_count = texel::offset((w.max(h) as f32).log2(), Rounding::Floor).saturating_add(1);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("riode-wgpu-image"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: mip_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut level: Vec<u8> = image.data.as_ref().clone();
    let (mut lw, mut lh) = (w, h);
    for mip in 0..mip_count {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &level,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(lw * 4),
                rows_per_image: Some(lh),
            },
            wgpu::Extent3d {
                width: lw,
                height: lh,
                depth_or_array_layers: 1,
            },
        );
        if mip + 1 >= mip_count {
            break;
        }
        let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
        level = box_downsample(&level, lw, lh, nw, nh);
        lw = nw;
        lh = nh;
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-wgpu-image-bind"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    ImageGpu {
        texture,
        _source: Some(Arc::clone(&image.data)),
        bind,
        w: image.width,
        h: image.height,
        key,
        generation: std::sync::atomic::AtomicU64::new(0),
        _gpu: crate::report::GpuAllocation::texture(
            meter,
            crate::report::mip_chain_bytes(
                image.width,
                image.height,
                wgpu::TextureFormat::Rgba8Unorm,
            ),
        ),
    }
}

/// 2x2 box filter over premultiplied RGBA8; odd source dims average the
/// clamped edge pixel (a max(1, ...) destination always has coverage).
fn box_downsample(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for dy in 0..dh {
        for dx in 0..dw {
            let sx0 = (dx * sw / dw).min(sw - 1);
            let sy0 = (dy * sh / dh).min(sh - 1);
            let sx1 = (((dx + 1) * sw / dw).max(sx0 + 1)).min(sw);
            let sy1 = (((dy + 1) * sh / dh).max(sy0 + 1)).min(sh);
            let n = (sx1 - sx0) * (sy1 - sy0);
            let mut acc = [0u32; 4];
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = ((sy * sw + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += src[i + c] as u32;
                    }
                }
            }
            let o = ((dy * dw + dx) * 4) as usize;
            for c in 0..4 {
                out[o + c] = u8::try_from(acc[c] / n).unwrap_or(u8::MAX);
            }
        }
    }
    out
}
