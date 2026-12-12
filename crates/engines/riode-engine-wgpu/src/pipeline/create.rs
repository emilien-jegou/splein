use super::{GlyphVertex, ImageVertex, Pipelines, RectVertex};
use riode_core::foundation::Resample;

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
pub(crate) const RENDER_PIPELINE_COUNT: usize = 8;

/// What the present blit is specialised on.
///
/// The three travel together — they are the shader's overridable constants, not three independent
/// parameters — and they come from the context's [`RenderOptions`](crate::RenderOptions) and its
/// swapchain, so a rebuild after a deferred surface configuration states all three again.
#[derive(Clone, Copy)]
pub(crate) struct BlitSpec {
    /// The swapchain's format: decides whether the shader encodes for display.
    pub format: wgpu::TextureFormat,
    /// Samples per device pixel, which picks the resample policy.
    pub render_scale: f32,
    /// Whether the quantization is dithered.
    pub dither: bool,
}

/// Builds the fullscreen blit pipeline for one swapchain format.
///
/// Kept separate so a deferred surface configuration (window not mapped at
/// init) can rebuild it if the supported format differs from the fallback.
pub(crate) fn create_blit_pipeline(
    device: &wgpu::Device,
    blit_layout: &wgpu::BindGroupLayout,
    spec: BlitSpec,
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let BlitSpec {
        format: swapchain_format,
        render_scale,
        dither,
    } = spec;
    let resolve = Resample::for_ratio(render_scale);
    let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-blit"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/solid.wgsl").into()),
    });
    let blit_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-wgpu-blit-pipe-layout"),
        bind_group_layouts: &[Some(blit_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-wgpu-blit-pipeline"),
        layout: Some(&blit_pipe_layout),
        vertex: wgpu::VertexState {
            module: &blit_shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &blit_shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                // Overridable constants are a slice of pairs now: the module declares what it
                // can be specialised on, and the host stops owning a map to prove it.
                constants: &[
                    (
                        "SRGB_ENCODE",
                        if crate::formats::encodes_for_display(swapchain_format) {
                            1.0
                        } else {
                            0.0
                        },
                    ),
                    (
                        "DITHER",
                        if dither { 1.0 } else { 0.0 },
                    ),
                    ("RESAMPLE_RATIO", f64::from(render_scale)),
                    ("RESAMPLE_TAPS", f64::from(resolve.taps())),
                ],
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
        multiview_mask: None,
        cache,
    })
}

struct PipelineDesc<'a> {
    label: &'static str,
    pipe_label: &'static str,
    shader: &'a wgpu::ShaderModule,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    layouts: &'a [&'a wgpu::BindGroupLayout],
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    /// The fragment entry point. Vertex stays `vs_main` everywhere: the difference between the glyph
    /// entries is what they sample, not what they are handed.
    fragment: &'static str,
    /// The process's pipeline cache, when the backend has one. Threaded rather than looked up so
    /// the description stays the complete input to the pipeline it builds.
    cache: Option<&'a wgpu::PipelineCache>,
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
        fragment,
        cache,
    } = desc;
    // The layout list became per-group optional: a group may be declared absent (a gap the
    // shader does not use), which is what lets one pipeline serve backends with different
    // binding surfaces.
    let group_layouts = layouts.iter().map(|layout| Some(*layout)).collect::<Vec<_>>();
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(pipe_label),
        bind_group_layouts: &group_layouts,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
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
        multiview_mask: None,
        cache,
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
        // Trilinear: a backdrop-reading stage picks a level, and a fractional one has to
        // blend its neighbours rather than snap to the sharper of the two.
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    (linear, nearest, effect)
}

/// The presentation blit's layout: the target plus a filtering sampler, because the blit
/// resolves a supersampled target onto the swapchain.
fn blit_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-wgpu-blit-layout"),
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
                    // Room for both riders this layout serves: the composite's 2-float
                    // source origin and the backdrop blur's 4-float sigma/direction. A
                    // smaller declaration rejects the wider shader struct at pipeline
                    // creation, and bind groups must also bind at least this much.
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            },
        ],
    })
}

/// The pass that builds a layer's backdrop snapshot pyramid.
///
/// It is not a scene pipeline: it sits between a layer's snapshot copy and the composite that
/// samples it, so it takes no ortho uniform and no vertex buffer, and writes (no blend) over
/// a target it fully covers.
///
/// The downsample reuses `glyph_layout` (one texture + one filtering sampler): the source
/// level is selected by binding that level's view, so one pipeline serves every level of the
/// chain. The kernel is [`crate::compose::downsample_source`].
fn snapshot_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    glyph_layout: &wgpu::BindGroupLayout,
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    // The kernel is the primitive's, not the engine's: `downsample_source` returns the module the
    // host derived `CAPTURE_SIGMA` from, with the tap spacing already substituted. A literal here
    // would be a second copy that can drift out of step with the value `blur_lod` divides by.
    let source = crate::compose::downsample_source();
    let mip_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-mip-downsample"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    build_pipeline(
        device,
        PipelineDesc {
            label: "riode-wgpu-mip-downsample-pipeline",
            pipe_label: "riode-wgpu-mip-downsample-pipe-layout",
            shader: &mip_shader,
            buffers: &[],
            layouts: &[glyph_layout],
            format,
            blend: None,
            fragment: "fs_main",
            cache,
        },
    )
}

/// One of the rect pipelines: same shader and vertex layout, differing only in the blend the
/// debug overlay needs.
struct RectPipe {
    label: &'static str,
    pipe_label: &'static str,
    blend: Option<wgpu::BlendState>,
}

fn rect_pipeline(
    build: super::PipelineBuild<'_>,
    shader: &wgpu::ShaderModule,
    ortho_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    pipe: RectPipe,
) -> wgpu::RenderPipeline {
    build_pipeline(
        build.device,
        PipelineDesc {
            label: pipe.label,
            pipe_label: pipe.pipe_label,
            shader,
            buffers: &[Some(RectVertex::layout())],
            layouts: &[ortho_layout],
            format,
            blend: pipe.blend,
            fragment: "fs_main",
            cache: build.cache,
        },
    )
}

/// The two glyph pipelines: the same shader and vertex layout, differing only in which fragment entry
/// they call.
///
/// `fs_main` multiplies a coverage texel by the run's colour; `fs_colour` samples a colour page and
/// keeps its pixels, scaling only opacity. The draw picks between them by the page's `Ink`, so the two
/// have to be built together — a caller that had one without the other could only bind the wrong
/// shader for a page.
fn glyph_pipelines(
    ctx: super::PipelineBuild<'_>,
    shader: &wgpu::ShaderModule,
    ortho_layout: &wgpu::BindGroupLayout,
    glyph_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let (device, cache) = (ctx.device, ctx.cache);
    let build = |label: &'static str, pipe_label: &'static str, fragment: &'static str| {
        build_pipeline(
            device,
            PipelineDesc {
                label,
                pipe_label,
                shader,
                buffers: &[Some(GlyphVertex::layout())],
                layouts: &[ortho_layout, glyph_layout],
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                fragment,
                cache,
            },
        )
    };
    (
        build(
            "riode-wgpu-glyph-pipeline",
            "riode-wgpu-glyph-pipe-layout",
            "fs_main",
        ),
        build(
            "riode-wgpu-glyph-colour-pipeline",
            "riode-wgpu-glyph-colour-pipe-layout",
            "fs_colour",
        ),
    )
}

/// The two rect pipelines: replace, and the premultiplied tint the damage overlay draws with.
///
/// Both read the same vertex layout and the same shader and differ only in the blend, so they are
/// built together. Split out of [`create_pipelines`] when that function reached the line budget:
/// the pair is a unit of its own, and the caller is a list of units.
fn rect_pipelines(
    build: super::PipelineBuild<'_>,
    shader: &wgpu::ShaderModule,
    ortho_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let replace = rect_pipeline(
        build,
        shader,
        ortho_layout,
        format,
        RectPipe {
            label: "riode-wgpu-rect-replace-pipeline",
            pipe_label: "riode-wgpu-rect-pipe-layout",
            blend: None,
        },
    );
    let tint = rect_pipeline(
        build,
        shader,
        ortho_layout,
        format,
        RectPipe {
            label: "riode-wgpu-rect-tint-pipeline",
            pipe_label: "riode-wgpu-rect-tint-pipe-layout",
            // Vertices are premultiplied linear (see `push_rect_dev`), so the debug tint
            // composites like every other premultiplied colour in the frame.
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        },
    );
    (replace, tint)
}

pub(crate) fn create_pipelines(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    blit: BlitSpec,
    cache: Option<&wgpu::PipelineCache>,
) -> Pipelines {
    let build = super::PipelineBuild { device, cache };
    // Rect pipeline (renders into the sRGB-tagged persistent target;
    // vertex colors arrive linear).
    let rect_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-wgpu-rect"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/rect.wgsl").into()),
    });
    let ortho_layout = ortho_bind_layout(device);
    let (rect_replace_pipeline, rect_tint_pipeline) =
        rect_pipelines(build, &rect_shader, &ortho_layout, target_format);
    let blit_layout = blit_layout(device);
    let blit_pipeline = create_blit_pipeline(device, &blit_layout, blit, cache);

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

    let (glyph_pipeline, glyph_colour_pipeline) = glyph_pipelines(
        build,
        &glyph_shader,
        &ortho_layout,
        &glyph_layout,
        target_format,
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
            buffers: &[Some(ImageVertex::layout())],
            layouts: &[&ortho_layout, &*glyph_layout],
            format: target_format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            fragment: "fs_main",
            cache,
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
            buffers: &[Some(RectVertex::layout())],
            layouts: &[&ortho_layout, &filter_layout],
            format: target_format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            fragment: "fs_main",
            cache,
        },
    );

    let mip_pipeline = snapshot_pipelines(device, target_format, &glyph_layout, cache);

    // Paths reuse the rect shader and vertex layout: the geometry arrives as
    // CPU-tessellated triangles in the path buffer, and blending is the
    // premultiplied over every other content draw uses.
    let path_pipeline = rect_pipeline(
        build,
        &rect_shader,
        &ortho_layout,
        target_format,
        RectPipe {
            label: "riode-wgpu-path-pipeline",
            pipe_label: "riode-wgpu-path-pipe-layout",
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        },
    );

    Pipelines {
        rect_replace_pipeline,
        rect_tint_pipeline,
        path_pipeline,
        ortho_layout,
        blit_layout,
        blit_pipeline,
        blit_format: blit.format,
        glyph_pipeline,
        glyph_colour_pipeline,
        glyph_layout,
        glyph_sampler_linear,
        glyph_sampler_nearest,
        effect_sampler,
        image_pipeline,
        filter_layout,
        composite_pipeline,
        mip_pipeline,
    }
}
