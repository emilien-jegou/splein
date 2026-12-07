use super::super::compiled::CompiledEffect;
use super::super::{EffectPipelineEntry, EffectPipelineSpec};

fn binding_size(uniform_size: usize) -> u64 {
    uniform_size.max(16).next_multiple_of(16) as u64
}

fn effect_geo_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-effect-geo-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                binding: 0,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                binding: 1,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        crate::material_pipeline::ELEMENT_GEO_BYTES,
                    ),
                },
                count: None,
            },
        ],
    })
}

fn effect_geo_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    ortho_buf: &wgpu::Buffer,
    material_geo_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-effect-g0-bg-cached"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: ortho_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(256),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: material_geo_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(crate::material_pipeline::ELEMENT_GEO_BYTES),
                }),
            },
        ],
    })
}

fn effect_tex_layout(
    device: &wgpu::Device,
    uniform_size: u64,
    has_uniforms: bool,
) -> wgpu::BindGroupLayout {
    let mut entries = vec![
        texture_entry(0),
        texture_entry(1),
        wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 2,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ];
    if has_uniforms {
        entries.push(wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 3,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(uniform_size),
            },
            count: None,
        });
    }
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-effect-tex-layout"),
        entries: &entries,
    })
}

/// The group a later composite group samples its predecessor through: one texture and one
/// sampler, in that order. Not `effect_tex_layout` with no uniforms — that layout is the
/// effect's own two-texture `src`/`dst` pair plus a sampler at binding 2, and a shader that
/// declares a sampler at binding 1 does not match it.
fn accumulated_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-effect-accumulated-layout"),
        entries: &[
            texture_entry(0),
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 1,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        visibility: wgpu::ShaderStages::FRAGMENT,
        binding,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn pipeline(
    build: crate::pipeline::PipelineBuild<'_>,
    shader: &wgpu::ShaderModule,
    layouts: &[&wgpu::BindGroupLayout],
    target_format: wgpu::TextureFormat,
    replace: bool,
) -> wgpu::RenderPipeline {
    let device = build.device;
    let group_layouts = layouts.iter().map(|layout| Some(*layout)).collect::<Vec<_>>();
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-effect-pipe-layout"),
        bind_group_layouts: &group_layouts,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-effect-pipeline"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(crate::pipeline::RectVertex::layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                // An intermediate group writes its own accumulation; the last one lands.
                blend: (!replace).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: build.cache,
    })
}

/// Builds an effect pipeline and the layouts its bind groups must be built against.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compile_effect(
    device: &wgpu::Device,
    wgsl: &str,
    uniform_size: usize,
    target_format: wgpu::TextureFormat,
    needs_accumulated: bool,
    replace: bool,
    cache: Option<&wgpu::PipelineCache>,
) -> CompiledEffect {
    let build = crate::pipeline::PipelineBuild { device, cache };
    let has_uniforms = uniform_size > 0;
    let size = binding_size(uniform_size);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-effect-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });

    let geo_layout = effect_geo_layout(device);
    let tex_layout = effect_tex_layout(device, size, has_uniforms);
    // A group past the first reads the one before it, in the group after the effect's own.
    let accumulated = needs_accumulated.then(|| accumulated_layout(device));

    let mut layouts: Vec<&wgpu::BindGroupLayout> = vec![&geo_layout, &tex_layout];
    if let Some(ref layout) = accumulated {
        layouts.push(layout);
    }
    let pipeline = pipeline(build, &shader, &layouts, target_format, replace);

    CompiledEffect {
        pipeline,
        geo_layout,
        tex_layout,
        accumulated_layout: accumulated,
    }
}

/// The draw-side half: the ortho and `ElementGeo` ring buffers, over the pipeline's layouts.
pub(crate) fn effect_entry(
    device: &wgpu::Device,
    ortho_buf: &wgpu::Buffer,
    material_geo_buf: &wgpu::Buffer,
    parts: CompiledEffect,
) -> EffectPipelineEntry {
    let geo_bind_group = effect_geo_bind_group(device, &parts.geo_layout, ortho_buf, material_geo_buf);
    EffectPipelineEntry {
        pipeline: parts.pipeline,
        geo_bind_group,
        tex_bind_layout: parts.tex_layout,
        accumulated_layout: parts.accumulated_layout,
    }
}

pub(crate) fn create_effect_pipeline(
    spec: EffectPipelineSpec<'_>,
    cache: Option<&wgpu::PipelineCache>,
) -> EffectPipelineEntry {
    let parts = compile_effect(
        spec.device,
        spec.wgsl,
        spec.uniform_size,
        spec.target_format,
        spec.needs_accumulated,
        spec.replace,
        cache,
    );
    effect_entry(
        spec.device,
        spec.ortho_buf,
        spec.material_geo_buf,
        parts,
    )
}
