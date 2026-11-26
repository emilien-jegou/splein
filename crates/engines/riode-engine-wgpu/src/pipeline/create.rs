use super::{GlyphVertex, ImageVertex, Pipelines, RectVertex};

fn ortho_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-wgpu-ortho-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            // Composite sampling reads the parent origin in the fragment stage.
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(16),
            },
            count: None,
        }],
    })
}

pub(crate) fn glyph_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-wgpu-glyph-layout"),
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

/// Render pipelines created by [`create_pipelines`]. Kept beside the creation
/// code so adding or removing one is a one-line change, and asserted by the
/// registry-backed test in `tests/gpu_memory.rs`.
pub(crate) const RENDER_PIPELINE_COUNT: usize = 5;

/// Builds the fullscreen blit pipeline for one swapchain format.
///
/// Kept separate so a deferred surface configuration (window not mapped at
/// init) can rebuild it if the supported format differs from the fallback.
pub(crate) fn create_blit_pipeline(
    device: &wgpu::Device,
    blit_layout: &wgpu::BindGroupLayout,
    swapchain_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-blit"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/solid.wgsl").into()),
    });
    let blit_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-wgpu-blit-pipe-layout"),
        bind_group_layouts: &[blit_layout],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-wgpu-blit-pipeline"),
        layout: Some(&blit_pipe_layout),
        vertex: wgpu::VertexState {
            module: &blit_shader,
            entry_point: "vs_main",
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &blit_shader,
            entry_point: "fs_main",
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &std::collections::HashMap::from([(
                    "SRGB_ENCODE".to_string(),
                    if swapchain_format.is_srgb() { 0.0 } else { 1.0 },
                )]),
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: swapchain_format,
                // Premultiplied blend: the shader output is already
                // premultiplied RGB + straight alpha. Opaque windows are
                // pixel-identical to the old replace (srcA = 1); on a
                // transparent window the alpha channel reaches the compositor.
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

struct PipelineDesc<'a> {
    label: &'static str,
    pipe_label: &'static str,
    shader: &'a wgpu::ShaderModule,
    buffers: &'a [wgpu::VertexBufferLayout<'a>],
    layouts: &'a [&'a wgpu::BindGroupLayout],
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
}

fn build_pipeline(device: &wgpu::Device, desc: PipelineDesc<'_>) -> wgpu::RenderPipeline {
    let PipelineDesc {
        label,
        pipe_label,
        shader,
        buffers,
        layouts,
        format,
        blend,
    } = desc;
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(pipe_label),
        bind_group_layouts: layouts,
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            compilation_options: Default::default(),
            buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn create_samplers(device: &wgpu::Device) -> (wgpu::Sampler, wgpu::Sampler, wgpu::Sampler) {
    let linear = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("riode-wgpu-glyph-sampler-linear"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("riode-wgpu-glyph-sampler-nearest"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let effect = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("riode-effect-sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    (linear, nearest, effect)
}

fn texture_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    })
}

fn filter_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-wgpu-filter-layout"),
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
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(8),
                },
                count: None,
            },
        ],
    })
}

pub(crate) fn create_pipelines(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    swapchain_format: wgpu::TextureFormat,
) -> Pipelines {
    // Rect pipeline (renders into the sRGB-tagged persistent target;
    // vertex colors arrive linear).
    let rect_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-rect"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/rect.wgsl").into()),
    });
    let ortho_layout = ortho_bind_layout(device);
    let rect_replace_pipeline = build_pipeline(
        device,
        PipelineDesc {
            label: "riode-wgpu-rect-replace-pipeline",
            pipe_label: "riode-wgpu-rect-pipe-layout",
            shader: &rect_shader,
            buffers: &[RectVertex::layout()],
            layouts: &[&ortho_layout],
            format: target_format,
            blend: None,
        },
    );
    let blit_layout = texture_layout(device, "riode-wgpu-blit-layout");
    let blit_pipeline = create_blit_pipeline(device, &blit_layout, swapchain_format);

    // Glyph pipeline (coverage atlas -> persistent target).
    //
    // Linear-light source-over: the fragment outputs straight linear RGB +
    // alpha*coverage (see glyph.wgsl); the sRGB-tagged target encodes on
    // store. Vertex colors arrive linearized at the CPU boundary.
    let glyph_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-glyph"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/glyph.wgsl").into()),
    });
    let glyph_layout = std::sync::Arc::new(glyph_bind_layout(device));
    let (glyph_sampler_linear, glyph_sampler_nearest, effect_sampler) = create_samplers(device);
    let glyph_sampler_linear = std::sync::Arc::new(glyph_sampler_linear);
    let glyph_sampler_nearest = std::sync::Arc::new(glyph_sampler_nearest);

    let glyph_pipeline = build_pipeline(
        device,
        PipelineDesc {
            label: "riode-wgpu-glyph-pipeline",
            pipe_label: "riode-wgpu-glyph-pipe-layout",
            shader: &glyph_shader,
            buffers: &[GlyphVertex::layout()],
            layouts: &[&ortho_layout, &*glyph_layout],
            format: target_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        },
    );

    // Image pipeline: premultiplied LINEAR bytes (ImageSource premultiplied
    // sRGB converted once at upload, see image.rs) composited as-is onto the
    // linear persistent target, premultiplied alpha, per-image bind group on
    // group 1 (same layout shape as the glyph atlas).

    let image_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-image"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/image.wgsl").into()),
    });
    let image_pipeline = build_pipeline(
        device,
        PipelineDesc {
            label: "riode-wgpu-image-pipeline",
            pipe_label: "riode-wgpu-image-pipe-layout",
            shader: &image_shader,
            buffers: &[ImageVertex::layout()],
            layouts: &[&ortho_layout, &*glyph_layout],
            format: target_format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        },
    );

    // Composite: layer source over the parent target (both render into
    // the sRGB-tagged scene targets).
    let composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-composite"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/composite.wgsl").into()),
    });
    let filter_layout = filter_layout(device);
    let composite_pipeline = build_pipeline(
        device,
        PipelineDesc {
            label: "riode-wgpu-composite-pipeline",
            pipe_label: "riode-wgpu-composite-pipe-layout",
            shader: &composite_shader,
            buffers: &[RectVertex::layout()],
            layouts: &[&ortho_layout, &filter_layout],
            format: target_format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        },
    );

    Pipelines {
        rect_replace_pipeline,
        ortho_layout,
        blit_layout,
        blit_pipeline,
        blit_format: swapchain_format,
        glyph_pipeline,
        glyph_layout,
        glyph_sampler_linear,
        glyph_sampler_nearest,
        effect_sampler,
        image_pipeline,
        filter_layout,
        composite_pipeline,
    }
}
