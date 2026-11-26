use super::super::MaterialPipelineEntry;

pub(crate) fn create_material_pipeline(
    device: &wgpu::Device,
    material_geo_buf: &wgpu::Buffer,
    material_uniform_buf: &wgpu::Buffer,
    wgsl: &str,
    uniform_size: usize,
    target_format: wgpu::TextureFormat,
) -> MaterialPipelineEntry {
    let has_uniforms = uniform_size > 0;
    // The generated shader declares `array<vec4<f32>, total/16>`, so the
    // binding must expose the whole composed struct, not a fixed 256 bytes
    // (a shadow alone is ~240 B and any second stage overflows it).
    let uniform_size = uniform_size.max(16).next_multiple_of(16) as u64;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-material-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });

    let geo_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-geo-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(48),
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
                buffer: material_geo_buf,
                offset: 0,
                size: wgpu::BufferSize::new(48),
            }),
        }],
    });

    let (uniform_bind_layout, uniform_bind_group) = if has_uniforms {
        let u_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        let u_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-material-uniform-bg-cached"),
            layout: &u_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: material_uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(uniform_size),
                }),
            }],
        });
        (Some(u_layout), Some(u_bg))
    } else {
        (None, None)
    };

    let mut layouts = vec![&geo_bind_layout];
    if let Some(ref u_layout) = uniform_bind_layout {
        layouts.push(u_layout);
    }

    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-material-pipe-layout"),
        bind_group_layouts: &layouts,
        push_constant_ranges: &[],
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-material-pipeline"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    MaterialPipelineEntry {
        pipeline,
        geo_bind_layout,
        geo_bind_group,
        uniform_bind_layout,
        uniform_bind_group,
    }
}
