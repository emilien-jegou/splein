// Responsibility: The blur stage's GPU resource helpers — the filter uniform
// block builder, the params buffer, and the offscreen target constructors.

use super::super::geometry::{FilterParams, PARAMS_ROWS};

/// One filter call's routing: the axis it runs on, its reach, and whether the
/// pass dilates or blurs and premultiplies.
pub(super) struct FilterCall {
    pub(super) dir: [f32; 2],
    pub(super) half_width: u32,
    pub(super) mode: u32,
    pub(super) premult: u32,
}

pub(super) fn filter_params(
    call: FilterCall,
    tint: [f32; 4],
    weights: &[f32],
) -> FilterParams {
    let FilterCall { dir, half_width, mode, premult } = call;
    let mut w = [[0.0f32; 4]; PARAMS_ROWS];
    for (i, weight) in weights.iter().enumerate() {
        w[i / 4][i % 4] = *weight;
    }
    FilterParams {
        ortho: [0.0, 0.0, 1.0, 1.0],
        tint,
        dir,
        _pad: [0; 2],
        weights: w,
        half_width,
        mode,
        premult,
        _pad_end: 0,
    }
}

pub(super) fn params_buffer(device: &wgpu::Device, queue: &wgpu::Queue, params: &FilterParams) -> wgpu::Buffer {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("riode-wgpu-text-shadow-params"),
        size: size_of::<FilterParams>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buf, 0, bytemuck::bytes_of(params));
    buf
}

pub(super) fn offscreen(
    device: &wgpu::Device,
    label: &str,
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(&format!("riode-wgpu-text-shadow-{label}")),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

pub(super) fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
