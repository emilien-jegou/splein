use super::super::{MaterialPipelineEntry, MaterialPipelineSpec};

fn material_bind_groups<'a>(
    device: &wgpu::Device,
    geo_buf: &'a wgpu::Buffer,
    uniform_buf: &'a wgpu::Buffer,
    uniform_size: u64,
    has_uniforms: bool,
) -> (
    wgpu::BindGroupLayout,
    wgpu::BindGroup,
    Option<wgpu::BindGroupLayout>,
    Option<wgpu::BindGroup>,
) {
    let geo_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-geo-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(crate::material_pipeline::ELEMENT_GEO_BYTES),
            },
            count: None,
        }],
    });
    let geo_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-material-geo-bg-cached"),
        layout: &geo_bind_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: geo_buf,
                offset: 0,
                size: wgpu::BufferSize::new(crate::material_pipeline::ELEMENT_GEO_BYTES),
            }),
        }],
    });
    let (uniform_bind_layout, uniform_bind_group) = if has_uniforms {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("riode-material-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 0,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(uniform_size),
                },
                count: None,
            }],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-material-uniform-bg-cached"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(uniform_size),
                }),
            }],
        });
        (Some(layout), Some(group))
    } else {
        (None, None)
    };
    (
        geo_bind_layout,
        geo_bind_group,
        uniform_bind_layout,
        uniform_bind_group,
    )
}

fn material_pipeline(
    build: crate::pipeline::PipelineBuild<'_>,
    shader: &wgpu::ShaderModule,
    layouts: &[&wgpu::BindGroupLayout],
    target_format: wgpu::TextureFormat,
    replace: bool,
) -> wgpu::RenderPipeline {
    let device = build.device;
    let group_layouts = layouts.iter().map(|layout| Some(*layout)).collect::<Vec<_>>();
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-material-pipe-layout"),
        bind_group_layouts: &group_layouts,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-material-pipeline"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                // An intermediate group writes the accumulation itself; only the last group
                // blends onto what was already there.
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

/// The capture's layout: the same texture and filtering sampler the composite phase binds,
/// in the group after the uniforms (see `riode_primitives::capture_group`).
fn capture_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 0,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 1,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

pub(crate) fn create_material_pipeline(
    spec: MaterialPipelineSpec<'_>,
    cache: Option<&wgpu::PipelineCache>,
) -> MaterialPipelineEntry {
    let build = crate::pipeline::PipelineBuild {
        device: spec.device,
        cache,
    };
    let MaterialPipelineSpec {
        device,
        material_geo_buf,
        material_uniform_buf,
        signature: _,
        wgsl,
        uniform_size,
        target_format,
        needs_capture,
        needs_accumulated,
        replace,
    } = spec;
    let has_uniforms = uniform_size > 0;
    // The generated shader declares `array<vec4<f32>, total/16>`, so the
    // binding must expose the whole composed struct, not a fixed 256 bytes
    // (a shadow alone is ~240 B and any second stage overflows it).
    let uniform_size = uniform_size.max(16).next_multiple_of(16) as u64;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-material-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });

    let (geo_bind_layout, geo_bind_group, uniform_bind_layout, uniform_bind_group) =
        material_bind_groups(
            device,
            material_geo_buf,
            material_uniform_buf,
            uniform_size,
            has_uniforms,
        );

    let mut layouts = vec![&geo_bind_layout];
    if let Some(ref u_layout) = uniform_bind_layout {
        layouts.push(u_layout);
    }
    // The capture follows the uniform group, which is the index the composed WGSL declares
    // (a shape-only group has no uniforms and takes it one group earlier).
    let capture = needs_capture.then(|| capture_layout(device, "riode-material-capture-layout"));
    if let Some(ref layout) = capture {
        layouts.push(layout);
    }
    // The previous group's output, in the group after the capture's.
    let accumulated =
        needs_accumulated.then(|| capture_layout(device, "riode-material-accumulated-layout"));
    if let Some(ref layout) = accumulated {
        layouts.push(layout);
    }

    let pipeline = material_pipeline(build, &shader, &layouts, target_format, replace);

    MaterialPipelineEntry {
        pipeline,
        geo_bind_group,
        uniform_bind_group,
        capture_layout: capture,
        accumulated_layout: accumulated,
    }
}
