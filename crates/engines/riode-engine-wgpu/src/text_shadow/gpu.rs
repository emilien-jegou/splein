// Responsibility: The engine-owned offscreen blur pipelines for text-shadow
// run silhouettes: coverage capture, spread dilate, separable Gaussian.

use super::super::pipeline::{GlyphVertex, glyph_bind_layout};

const WGSL: &str = include_str!("../shaders/text_shadow.wgsl");

/// One soft layer's offscreen render: coverage → (dilate) → (blur) → a
/// premultiplied linear RGBA8 texture the image pipeline composites as-is.
pub(crate) struct ShadowPipelines {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Glyph quads into an R8 coverage target, max-blended (union).
    coverage: wgpu::RenderPipeline,
    /// Separable filter passes into R8 intermediates.
    filter_r8: wgpu::RenderPipeline,
    /// Final pass into Rgba8Unorm: rgb = tint · coverage, a = coverage.
    filter_rgba8: wgpu::RenderPipeline,
}

fn filter_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-wgpu-text-shadow-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                binding: 0,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 1,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 2,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

/// The union blend: max(src, dst) per channel, so overlapping glyphs merge
/// into one silhouette instead of summing coverage.
fn union_blend() -> Option<wgpu::BlendState> {
    Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        },
    })
}

fn filter_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_filter"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl ShadowPipelines {
    /// Compiles the stage's pipelines. Called lazily on the first soft layer.
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let layout = filter_layout(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("riode-wgpu-text-shadow"),
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("riode-wgpu-text-shadow-coverage-layout"),
            bind_group_layouts: &[Some(&layout), Some(&glyph_bind_layout(device))],
            immediate_size: 0,
        });
        let coverage = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("riode-wgpu-text-shadow-coverage"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_glyph"),
                compilation_options: Default::default(),
                buffers: &[Some(GlyphVertex::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_glyph"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::R8Unorm,
                    blend: union_blend(),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let filter_r8 =
            filter_pipeline(device, &module, &layout, wgpu::TextureFormat::R8Unorm,
                "riode-wgpu-text-shadow-filter-r8");
        let filter_rgba8 =
            filter_pipeline(device, &module, &layout, wgpu::TextureFormat::Rgba8Unorm,
                "riode-wgpu-text-shadow-filter-rgba8");
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("riode-wgpu-text-shadow-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        Self {
            layout,
            sampler,
            coverage,
            filter_r8,
            filter_rgba8,
        }
    }
}

pub(crate) mod render;
mod resources;

#[cfg(test)]
#[path = "gpu/tests.rs"]
mod tests;
