use super::super::compiled::CompiledMaterial;
use super::super::{MaterialPipelineEntry, MaterialPipelineSpec};
use super::layouts::{binding_size, capture_layout, element_geo_bytes, geo_layout, uniform_layout};
use super::super::super::compose::Lane;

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
    lane: Lane,
    replace: bool,
    cache: Option<&wgpu::PipelineCache>,
) -> CompiledMaterial {
    let build = crate::pipeline::PipelineBuild { device, cache };
    let has_uniforms = uniform_size > 0;
    // Where a compile's time goes, since the two halves scale with different things: the module is
    // `naga` reading our composed WGSL on this thread, the pipeline is `naga` emitting SPIR-V and
    // the driver turning that into a binary. A frame that waits for both cannot tell them apart.
    let traced = riode_core::runtime::frame_trace::enabled().then(std::time::Instant::now);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-material-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let module_ns = traced.map(|at| at.elapsed().as_nanos());

    let geo_layout = geo_layout(device, lane);
    let uniform_layout = has_uniforms.then(|| uniform_layout(device, uniform_size, lane));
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
    let pipeline_started = traced.map(|_| std::time::Instant::now());
    let pipeline = pipeline(build, &shader, &layouts, target_format, replace);
    if let (Some(module_ns), Some(pipeline_started)) = (module_ns, pipeline_started) {
        riode_core::runtime::frame_trace::event(
            "prewarm.split",
            format_args!(
                "module_ns={module_ns} pipeline_ns={} wgsl={}",
                pipeline_started.elapsed().as_nanos(),
                wgsl.len()
            ),
        );
    }

    CompiledMaterial {
        pipeline,
        geo_layout,
        uniform_layout,
        capture_layout: capture,
        accumulated_layout: accumulated,
    }
}

/// The draw-side half: the ring buffers' bind groups, over the layouts the pipeline was built with.
#[allow(clippy::too_many_arguments)] // the pipeline's identity and the buffers it pins: one call site
pub(crate) fn material_entry(
    device: &wgpu::Device,
    geo_buf: &wgpu::Buffer,
    uniform_buf: &wgpu::Buffer,
    uniform_size: usize,
    lane: Lane,
    parts: CompiledMaterial,
) -> MaterialPipelineEntry {
    let size = binding_size(uniform_size);
    let mut geo_entries = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: geo_buf,
            offset: 0,
            size: wgpu::BufferSize::new(element_geo_bytes()),
        }),
    }];
    if lane.is_instanced() {
        // Unbounded: a batch's length is not a property of the pipeline — the draw decides it,
        // and the dynamic offset names where the run starts.
        geo_entries.push(wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: geo_buf,
                offset: 0,
                size: None,
            }),
        });
    }
    let geo_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-material-geo-bg-cached"),
        layout: &parts.geo_layout,
        entries: &geo_entries,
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
                    // A batch's payload is an array: its length is the draw's, so the binding runs
                    // to the end of the ring and the dynamic offset names its first slot.
                    size: match lane {
                        Lane::One => wgpu::BufferSize::new(size),
                        Lane::Instances => None,
                    },
                }),
            }],
        })
    });
    MaterialPipelineEntry {
        pipeline: parts.pipeline,
        geo_bind_group,
        lane,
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
        spec.lane,
        spec.replace,
        cache,
    );
    material_entry(
        spec.device,
        spec.material_geo_buf,
        spec.material_uniform_buf,
        spec.uniform_size,
        spec.lane,
        parts,
    )
}
