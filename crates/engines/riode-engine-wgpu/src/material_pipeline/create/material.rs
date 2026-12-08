use super::super::compiled::CompiledMaterial;
use super::super::{MaterialPipelineEntry, MaterialPipelineSpec};

/// Bytes of the dynamic uniform binding holding `ElementGeo`.
fn element_geo_bytes() -> u64 {
    crate::material_pipeline::ELEMENT_GEO_BYTES
}

/// Rounds a uniform struct size the way the generated shader declares it.
///
/// The generated shader declares `array<vec4<f32>, total/16>`, so the binding must expose the whole
/// composed struct, not a fixed 256 bytes (a shadow alone is ~240 B and any second stage overflows
/// it).
fn binding_size(uniform_size: usize) -> u64 {
    uniform_size.max(16).next_multiple_of(16) as u64
}

fn geo_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-geo-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(element_geo_bytes()),
            },
            count: None,
        }],
    })
}

fn uniform_layout(device: &wgpu::Device, uniform_size: u64) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
    })
}

/// The capture's layout: the same texture and filtering sampler the composite phase binds,
/// in the group after the uniforms (see `riode_render_contract::capture_group`).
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

/// Builds a material pipeline and the layouts its bind groups must be built against.
///
/// Needs nothing but the device and the composed WGSL, which is what lets this run on the compile
/// thread while the frame it was discovered in goes on to be dropped unsubmitted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compile_material(
    device: &wgpu::Device,
    wgsl: &str,
    uniform_size: usize,
    target_format: wgpu::TextureFormat,
    needs_capture: bool,
    needs_accumulated: bool,
    replace: bool,
    cache: Option<&wgpu::PipelineCache>,
) -> CompiledMaterial {
    let build = crate::pipeline::PipelineBuild { device, cache };
    let size = binding_size(uniform_size);
    let has_uniforms = uniform_size > 0;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-material-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });

    let geo_layout = geo_layout(device);
    let uniform_layout = has_uniforms.then(|| uniform_layout(device, size));
    let mut layouts = vec![&geo_layout];
    if let Some(ref layout) = uniform_layout {
        layouts.push(layout);
    }
    // The capture follows the uniform group, which is the index the composed WGSL declares
    // (a shape-only group has no uniforms and takes it one group earlier).
    let capture = needs_capture.then(|| capture_layout(device, "riode-material-capture-layout"));
    if let Some(ref layout) = capture {
        layouts.push(layout);
    }
    // The previous group's output, in the group after the capture's.
    let accumulated = needs_accumulated
        .then(|| capture_layout(device, "riode-material-accumulated-layout"));
    if let Some(ref layout) = accumulated {
        layouts.push(layout);
    }
    let pipeline = pipeline(build, &shader, &layouts, target_format, replace);

    CompiledMaterial {
        pipeline,
        geo_layout,
        uniform_layout,
        capture_layout: capture,
        accumulated_layout: accumulated,
    }
}

/// The draw-side half: the ring buffers' bind groups, over the layouts the pipeline was built with.
pub(crate) fn material_entry(
    device: &wgpu::Device,
    geo_buf: &wgpu::Buffer,
    uniform_buf: &wgpu::Buffer,
    uniform_size: usize,
    parts: CompiledMaterial,
) -> MaterialPipelineEntry {
    let size = binding_size(uniform_size);
    let geo_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-material-geo-bg-cached"),
        layout: &parts.geo_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: geo_buf,
                offset: 0,
                size: wgpu::BufferSize::new(element_geo_bytes()),
            }),
        }],
    });
    let uniform_bind_group = parts.uniform_layout.as_ref().map(|layout| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-material-uniform-bg-cached"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(size),
                }),
            }],
        })
    });
    MaterialPipelineEntry {
        pipeline: parts.pipeline,
        geo_bind_group,
        uniform_bind_group,
        capture_layout: parts.capture_layout,
        accumulated_layout: parts.accumulated_layout,
    }
}

pub(crate) fn create_material_pipeline(
    spec: MaterialPipelineSpec<'_>,
    cache: Option<&wgpu::PipelineCache>,
) -> MaterialPipelineEntry {
    let parts = compile_material(
        spec.device,
        spec.wgsl,
        spec.uniform_size,
        spec.target_format,
        spec.needs_capture,
        spec.needs_accumulated,
        spec.replace,
        cache,
    );
    material_entry(
        spec.device,
        spec.material_geo_buf,
        spec.material_uniform_buf,
        spec.uniform_size,
        parts,
    )
}
