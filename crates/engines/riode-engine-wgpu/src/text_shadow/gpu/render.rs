// Responsibility: One soft layer's offscreen render: coverage capture, spread
// dilate, separable Gaussian blur, premultiplied composite texture.

use std::sync::Arc;

use super::resources::{FilterCall, filter_params, offscreen, params_buffer, view};
use super::ShadowPipelines;
use super::super::super::command::RunSegment;
use super::super::counts;
use super::super::texel::{self, Rounding};
use super::super::super::glyph::atlas::GlyphAtlas;
use super::super::super::image::ImageGpu;
use super::super::super::pipeline::GlyphVertex;
use super::super::geometry::{FilterParams, PARAMS_ROWS, gaussian_weights, sigma_device};
use riode_core::foundation::{Color, ResolvedRect};
use riode_core::scene::glyph_shadow::GlyphShadowLayer;

/// The filter's fixed resources: device, queue, pipeline and the debug label.
struct FilterCtx<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    pipeline: &'a wgpu::RenderPipeline,
    label: &'a str,
}

/// One filter job: the source and destination views and the params, so the
/// filter call stays at three arguments — the job carries src/dst/params.
struct FilterJob<'a> {
    src: &'a wgpu::TextureView,
    dst: &'a wgpu::TextureView,
    params: FilterParams,
}

impl ShadowPipelines {
    /// Captures the sharp run's glyph quads into an R8 coverage target, then
    /// runs the layer's spread dilation (separable max, an exact square
    /// structuring element) and Gaussian blur (two separable passes), and
    /// premultiplies the shadow tint into the final RGBA texture.
    ///
    /// All passes encode into one command buffer submitted here; the
    /// composite samples it later in the frame's own passes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        verts: &[GlyphVertex],
        segments: &[RunSegment],
        atlas: &GlyphAtlas,
        target: ResolvedRect,
        size: (u32, u32),
        layer: &GlyphShadowLayer,
        scale: f32,
        color: &Color,
    ) -> Option<wgpu::Texture> {
        let (w, h) = size;
        let coverage = offscreen(device, "coverage", w, h, wgpu::TextureFormat::R8Unorm);
        let tmp = offscreen(device, "blur-scratch", w, h, wgpu::TextureFormat::R8Unorm);
        let out = offscreen(device, "blur-out", w, h, wgpu::TextureFormat::Rgba8Unorm);
        let cov_view = view(&coverage);
        let tmp_view = view(&tmp);
        let out_view = view(&out);
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("riode-wgpu-text-shadow-verts"),
            size: verts.len() as u64 * size_of::<GlyphVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vbuf, 0, bytemuck::cast_slice(verts));

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("riode-wgpu-text-shadow"),
        });
        self.capture_coverage(
            &mut enc, &cov_view, &vbuf, segments, atlas, target, (w, h), device, queue,
        );
        // Spread: two separable max passes — an exact square structuring
        // element (dilate H then dilate V), so the dilation the grammar
        // names is real, not an approximation.
        let spread_half = texel::offset(layer.spread * scale, Rounding::Nearest);
        let dilated = if spread_half > 0 {
            let dilate_ctx = FilterCtx { device, queue, pipeline: &self.filter_r8, label: "dilate" };
            self.filter_pass(&mut enc, &FilterJob {
                src: &cov_view, dst: &tmp_view,
                params: filter_params(FilterCall { dir: [1.0, 0.0], half_width: spread_half, mode: 1, premult: 0 }, [0.0; 4], &[]),
            }, &dilate_ctx);
            self.filter_pass(&mut enc, &FilterJob {
                src: &tmp_view, dst: &cov_view,
                params: filter_params(FilterCall { dir: [0.0, 1.0], half_width: spread_half, mode: 1, premult: 0 }, [0.0; 4], &[]),
            }, &dilate_ctx);
            &cov_view
        } else {
            &cov_view
        };
        // Blur: two separable Gaussian passes; the final one premultiplies
        // the shadow tint (rgb = tint · coverage) into the RGBA output. With
        // no sigma (spread only) the coverage copies through the premultiply
        // pass with an identity kernel.
        let lin = color.to_linear();
        let k = (lin.a * layer.opacity).clamp(0.0, 1.0);
        let tint = [lin.r * k, lin.g * k, lin.b * k, 0.0];
        let (weights, half) = gaussian_weights(sigma_device(layer.sigma, scale));
        if half > 0 {
            let blur_ctx = FilterCtx { device, queue, pipeline: &self.filter_r8, label: "blur" };
            self.filter_pass(&mut enc, &FilterJob {
                src: dilated, dst: &tmp_view,
                params: filter_params(FilterCall { dir: [1.0, 0.0], half_width: counts::fitted(half), mode: 0, premult: 0 }, [0.0; 4], &weights),
            }, &blur_ctx);
            let out_ctx = FilterCtx { device, queue, pipeline: &self.filter_rgba8, label: "blur-v" };
            self.filter_pass(&mut enc, &FilterJob {
                src: &tmp_view, dst: &out_view,
                params: filter_params(FilterCall { dir: [0.0, 1.0], half_width: counts::fitted(half), mode: 0, premult: 1 }, tint, &weights),
            }, &out_ctx);
        } else {
            let out_ctx = FilterCtx { device, queue, pipeline: &self.filter_rgba8, label: "premultiply" };
            self.filter_pass(&mut enc, &FilterJob {
                src: dilated, dst: &out_view,
                params: filter_params(FilterCall { dir: [0.0, 0.0], half_width: 0, mode: 0, premult: 1 }, tint, &weights),
            }, &out_ctx);
        }
        queue.submit([enc.finish()]);
        Some(out)
    }

    /// The coverage capture: the sharp run's glyph quads replayed into the R8
    /// target with MAX blending, so overlapping glyphs merge into one
    /// silhouette — the union the blur blurs.
    #[allow(clippy::too_many_arguments)]
    fn capture_coverage(
        &self,
        enc: &mut wgpu::CommandEncoder,
        cov_view: &wgpu::TextureView,
        vbuf: &wgpu::Buffer,
        segments: &[RunSegment],
        atlas: &GlyphAtlas,
        target: ResolvedRect,
        (w, h): (u32, u32),
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("riode-wgpu-text-shadow-coverage"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                view: cov_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.coverage);
        pass.set_vertex_buffer(0, vbuf.slice(..));
        for seg in segments {
            let params = FilterParams {
                ortho: [target.x, target.y, w as f32, h as f32],
                tint: [0.0; 4],
                dir: [0.0, 0.0],
                _pad: [0; 2],
                weights: [[0.0f32; 4]; PARAMS_ROWS],
                half_width: 0,
                mode: 0,
                premult: 0,
                _pad_end: 0,
            };
            // The draw and the sampler bind have to be the page the atlas actually holds.
            let Some(atlas_page) = atlas.page(seg.page) else {
                tracing::warn!(page = seg.page, "riode: text-shadow segment names a missing atlas page");
                continue;
            };
            let ubuf = params_buffer(device, queue, &params);
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("riode-wgpu-text-shadow-coverage-bind"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(atlas_page.view()) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            pass.set_bind_group(0, &bind, &[]);
            pass.set_bind_group(1, atlas_page.bind_group(true), &[]);
            pass.draw(seg.vert_start..seg.vert_start + seg.vert_count, 0..1);
        }
    }

    fn filter_pass(
        &self,
        enc: &mut wgpu::CommandEncoder,
        job: &FilterJob<'_>,
        ctx: &FilterCtx<'_>,
    ) {
        let FilterJob { src, dst, params } = job;
        let (device, queue, pipeline, label) = (ctx.device, ctx.queue, ctx.pipeline, ctx.label);
        let ubuf = params_buffer(device, queue, params);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-text-shadow-filter-bind"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                view: dst,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The texture a blur stage produced, with the identity its adoption books under.
pub(crate) struct RenderedTexture {
    pub texture: wgpu::Texture,
    pub w: u32,
    pub h: u32,
    /// The stage's tagged counter, never an image allocation pointer.
    pub key: usize,
}

/// Adopts the blur output as an image bind: view, bind group and byte
/// booking, no upload and no map entry — the stage's cache owns the
/// lifetime.
pub(crate) fn adopt_rendered(
    meter: &Arc<crate::report::GpuMeter>,
    device: &wgpu::Device,
    rendered: RenderedTexture,
) -> Arc<ImageGpu> {
    let RenderedTexture { texture, w, h, key } = rendered;
    let layout = crate::pipeline::glyph_bind_layout(device);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("riode-wgpu-text-shadow-composite-sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-wgpu-text-shadow-composite-bind"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    ImageGpu::wrap(super::super::super::image::Rendered {
        meter,
        texture,
        w,
        h,
        key,
        bind,
    })
}
