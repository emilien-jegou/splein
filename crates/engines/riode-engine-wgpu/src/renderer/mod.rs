// Responsibility: Coordinates frame orchestration, chunk damage culling, and presentation rendering.

pub mod buffers;
pub mod layers;
pub mod material_runner;
pub mod readback;
pub mod scene_pass;

use crate::glyph::raster::GlyphRasterizer;
use riode::foundation::{Color, DamageRegion, ResolvedRect};
use riode::render::BackendError;
use riode::scene::scene::Scene;
use std::time::{Duration, Instant};
use tracing::instrument;

use crate::cache::{chunk_key, CachedChunk, ChunkCache};
use crate::command::Batch;
use crate::context::WgpuContext;
use crate::glyph::atlas::GlyphAtlas;
use crate::image::ImageCache;
use crate::material_pipeline::MaterialPipelineCache;
use crate::pipeline::{create_pipelines, Pipelines};
use crate::renderer::buffers::StagingBuffers;
use crate::renderer::layers::LayerPool;
use crate::renderer::readback::ReadbackBuffer;
use crate::renderer::scene_pass::ScenePassExecutor;

pub(crate) fn effect_backdrop_margin(
    paint: &riode::foundation::LayerPaint,
    region: &ResolvedRect,
    scale: f32,
) -> f32 {
    let Some(effect) = paint.composite.as_ref() else {
        return 0.0;
    };
    let dpr = scale.max(f32::EPSILON);
    let geo =
        riode::foundation::Geo::new(region.width / dpr, region.height / dpr, [0.0; 4], 0.0);
    (effect.backdrop_outsets(&geo) * dpr).ceil()
}

fn replay_cached_chunk(batch: &mut Batch, cached: &CachedChunk) {
    let rect_base = batch.rect_verts.len() as u32;
    let glyph_base = batch.glyph_verts.len() as u32;
    let image_base = batch.image_verts.len() as u32;
    let image_bind_base = batch.image_binds.len() as u32;

    cached.append_rebased(
        0.0,
        0.0,
        &mut batch.rect_verts,
        &mut batch.glyph_verts,
        &mut batch.image_verts,
    );
    batch.image_binds.extend(cached.image_binds.iter().cloned());
    batch.ops.extend(
        cached
            .ops
            .iter()
            .map(|op| ChunkCache::rebased(op, rect_base, glyph_base, image_base, image_bind_base)),
    );
}

/// Writes changed, 4-byte-aligned spans. Small equal gaps are coalesced to
/// avoid turning scattered vertex changes into excessive queue calls.
fn write_dirty_bytes(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    shadow: &mut Vec<u8>,
    bytes: &[u8],
    force_full: bool,
) -> usize {
    if bytes.is_empty() {
        shadow.clear();
        return 0;
    }
    if force_full || shadow.is_empty() {
        queue.write_buffer(buffer, 0, bytes);
        shadow.clear();
        shadow.extend_from_slice(bytes);
        return bytes.len();
    }

    const COALESCE_GAP: usize = 64;
    let mut written = 0;
    let mut start: Option<usize> = None;
    let mut end = 0;
    let mut offset = 0;
    while offset < bytes.len() {
        let next = (offset + 4).min(bytes.len());
        let changed = shadow.get(offset..next) != Some(&bytes[offset..next]);
        if changed {
            if start.is_none() {
                start = Some(offset);
            }
            end = next;
        } else if start.is_some() && offset.saturating_sub(end) > COALESCE_GAP {
            let span_start = start.take().unwrap();
            queue.write_buffer(buffer, span_start as u64, &bytes[span_start..end]);
            written += end - span_start;
        }
        offset = next;
    }
    if let Some(span_start) = start {
        queue.write_buffer(buffer, span_start as u64, &bytes[span_start..end]);
        written += end - span_start;
    }
    shadow.clear();
    shadow.extend_from_slice(bytes);
    written
}

fn to_wgpu(c: Color) -> wgpu::Color {
    wgpu::Color {
        r: c.r as f64,
        g: c.g as f64,
        b: c.b as f64,
        a: c.a as f64,
    }
}

/// Clear color for the sRGB-tagged persistent target. wgpu passes clear
/// values raw to the backend, and Vulkan treats them as LINEAR on sRGB
/// formats ("clear value being treated as linear if the image is sRGB") —
/// so the author color converts here, once, like every other pipeline
/// input. Rendered damage repaints agree (BaseQuads carry linear vertex
/// colors).
fn to_wgpu_clear(c: Color) -> wgpu::Color {
    to_wgpu(c.to_linear())
}

pub struct WgpuRenderer {
    pub gpu: WgpuContext,
    pub pipes: Pipelines,
    pub batch: Batch,
    pub atlas: GlyphAtlas,
    pub raster: GlyphRasterizer,
    pub buffers: StagingBuffers,
    rect_upload_shadow: Vec<u8>,
    glyph_upload_shadow: Vec<u8>,
    image_upload_shadow: Vec<u8>,
    ortho_upload_shadow: Vec<u8>,
    pub glyph_bg_linear: wgpu::BindGroup,
    pub glyph_bg_nearest: wgpu::BindGroup,
    blit_bg: wgpu::BindGroup,
    pub images: ImageCache,
    pub scale: f32,
    pub chunks: ChunkCache,
    pub clear_next: bool,
    pub readback: ReadbackBuffer,
    pub layers: LayerPool,
    pub materials: MaterialPipelineCache,
    scroll_scratch: wgpu::Texture,
}

impl WgpuRenderer {
    fn create_blit_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            }],
        })
    }

    fn create_scroll_scratch(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("riode-wgpu-scroll-scratch"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    pub fn new(gpu: WgpuContext) -> Self {
        Self::new_profiled(gpu).0
    }

    pub(crate) fn new_profiled(gpu: WgpuContext) -> (Self, Duration, Duration) {
        let phase_started = Instant::now();
        let pipes = create_pipelines(
            &gpu.device,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            gpu.config.format,
        );
        let pipelines_elapsed = phase_started.elapsed();
        let phase_started = Instant::now();
        let buffers = StagingBuffers::new(
            &gpu.device,
            &pipes.ortho_layout,
            gpu.config.width,
            gpu.config.height,
        );
        let blit_bg =
            Self::create_blit_bind_group(&gpu.device, &pipes.blit_layout, &gpu.persistent_view);
        let atlas = GlyphAtlas::new(&gpu.device);
        let scroll_scratch =
            Self::create_scroll_scratch(&gpu.device, gpu.config.width, gpu.config.height);

        let glyph_bg_linear = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-glyph-bg-linear"),
            layout: &pipes.glyph_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipes.glyph_sampler_linear),
                },
            ],
        });
        let glyph_bg_nearest = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-glyph-bg-nearest"),
            layout: &pipes.glyph_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipes.glyph_sampler_nearest),
                },
            ],
        });

        let renderer = Self {
            buffers,
            rect_upload_shadow: Vec::new(),
            glyph_upload_shadow: Vec::new(),
            image_upload_shadow: Vec::new(),
            ortho_upload_shadow: Vec::new(),
            pipes,
            batch: Batch::new(),
            atlas,
            raster: GlyphRasterizer::new(),
            glyph_bg_linear,
            glyph_bg_nearest,
            blit_bg,
            images: ImageCache::new(&gpu.device),
            scale: 1.0,
            chunks: ChunkCache::default(),
            clear_next: true,
            readback: ReadbackBuffer::new(),
            layers: LayerPool::new(),
            materials: MaterialPipelineCache::default(),
            scroll_scratch,
            gpu,
        };
        (renderer, pipelines_elapsed, phase_started.elapsed())
    }

    pub fn set_scale(&mut self, dsf: f32) {
        self.scale = if dsf.is_finite() {
            dsf.clamp(0.5, 4.0)
        } else {
            1.0
        };
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (ow, oh) = (self.gpu.config.width, self.gpu.config.height);
        self.gpu.resize(width, height);
        if ow != self.gpu.config.width || oh != self.gpu.config.height {
            self.scroll_scratch = Self::create_scroll_scratch(
                &self.gpu.device,
                self.gpu.config.width,
                self.gpu.config.height,
            );
            let (buf, bg) = StagingBuffers::create_ortho(
                &self.gpu.device,
                &self.pipes.ortho_layout,
                self.gpu.config.width,
                self.gpu.config.height,
            );
            self.buffers.ortho_buf = buf;
            self.buffers.ortho_bg = bg;
            self.ortho_upload_shadow.clear();
            self.blit_bg = Self::create_blit_bind_group(
                &self.gpu.device,
                &self.pipes.blit_layout,
                &self.gpu.persistent_view,
            );
            self.clear_next = true;
            self.chunks.clear();
            self.layers.clear();
        }
    }

    /// Apply retained-pixel scroll moves before rendering exposed damage.
    pub fn apply_scroll_shifts(&self, shifts: &[riode::foundation::ScrollShift]) {
        if shifts.is_empty() || self.clear_next {
            return;
        }
        let mut enc = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("riode-scroll-shift"),
            });
        let sw = self.gpu.config.width as i32;
        let sh = self.gpu.config.height as i32;

        for shift in shifts {
            let dx = (shift.delta.x * self.scale).round() as i32;
            let dy = (shift.delta.y * self.scale).round() as i32;
            let clip_x = (shift.clip.x * self.scale).round() as i32;
            let clip_y = (shift.clip.y * self.scale).round() as i32;
            let clip_w = (shift.clip.width * self.scale).round() as i32;
            let clip_h = (shift.clip.height * self.scale).round() as i32;
            let (src_x, dst_x, copy_w) = if dx >= 0 {
                (clip_x, clip_x + dx, clip_w - dx)
            } else {
                (clip_x - dx, clip_x, clip_w + dx)
            };
            let (src_y, dst_y, copy_h) = if dy >= 0 {
                (clip_y, clip_y + dy, clip_h - dy)
            } else {
                (clip_y - dy, clip_y, clip_h + dy)
            };
            let copy_valid = copy_w > 0
                && copy_h > 0
                && src_x >= 0
                && src_y >= 0
                && src_x + copy_w <= sw
                && src_y + copy_h <= sh
                && dst_x >= 0
                && dst_y >= 0
                && dst_x + copy_w <= sw
                && dst_y + copy_h <= sh;

            riode::runtime::frame_trace::event(
                "raster.scroll_shift",
                format_args!(
                    "clip={:?} delta=({}, {}) src=({}, {}) dst=({}, {}) size={}x{} copy_valid={copy_valid}",
                    shift.clip,
                    dx,
                    dy,
                    src_x,
                    src_y,
                    dst_x,
                    dst_y,
                    copy_w.max(0),
                    copy_h.max(0),
                ),
            );
            if copy_valid {
                // Texture-to-texture copies cannot use overlapping source and
                // destination subresources. Stage through a distinct texture.
                enc.copy_texture_to_texture(
                    wgpu::ImageCopyTexture {
                        texture: &self.gpu.persistent,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: src_x as u32,
                            y: src_y as u32,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::ImageCopyTexture {
                        texture: &self.scroll_scratch,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: copy_w as u32,
                        height: copy_h as u32,
                        depth_or_array_layers: 1,
                    },
                );
                enc.copy_texture_to_texture(
                    wgpu::ImageCopyTexture {
                        texture: &self.scroll_scratch,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::ImageCopyTexture {
                        texture: &self.gpu.persistent,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: dst_x as u32,
                            y: dst_y as u32,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: copy_w as u32,
                        height: copy_h as u32,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        self.gpu.queue.submit(Some(enc.finish()));
    }

    #[instrument(skip_all, fields(clear = %self.clear_next, scale = %self.scale))]
    pub fn render_scene_offscreen(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<(), BackendError> {
        self.render_scene_offscreen_inner(scene, base_color, damage, None)
            .map(|_| ())
    }

    fn render_scene_offscreen_inner(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
        present_view: Option<&wgpu::TextureView>,
    ) -> Result<riode::runtime::RendererCounters, BackendError> {
        let _raster_batch_probe =
            riode::runtime::semantic_probe(riode::runtime::Marker::RasterBatch);
        let clear = if self.clear_next {
            self.clear_next = false;
            true
        } else {
            damage.is_empty() || std::env::var("RIODE_TEMP_FULL_CLEAR").is_ok()
        };
        riode::runtime::frame_trace::event(
            "raster.begin",
            format_args!(
                "clear={clear} scale={:.3} damage={:?} scene_chunks={}",
                self.scale,
                damage.rects(),
                scene.chunks.len(),
            ),
        );
        let stale = std::mem::take(&mut self.layers.stale_root_layers);

        self.buffers.reset_material_cursors();
        self.atlas.next_frame();
        self.chunks.next_frame();
        let cache_hits_before = self.chunks.hits;
        let cache_misses_before = self.chunks.misses;
        self.images.next_frame();
        self.batch.set_scale(self.scale);
        self.batch.reset();

        if !clear {
            self.batch.emit_damage_base(damage, self.scale, base_color);
            for r in &stale {
                self.batch.emit_base_rect_dev(r, base_color);
            }
        }
        let mut repaint = DamageRegion::new();
        for rect in damage.rects() {
            repaint.push(*rect);
        }
        for rect in &stale {
            repaint.push(ResolvedRect::new(
                rect.x / self.scale,
                rect.y / self.scale,
                rect.width / self.scale,
                rect.height / self.scale,
            ));
        }

        let viewport = ResolvedRect::new(
            0.0,
            0.0,
            self.gpu.config.width as f32 / self.scale,
            self.gpu.config.height as f32 / self.scale,
        );

        let measure_renderer_timing = riode::runtime::renderer_timing_enabled();
        let scene_build_started = measure_renderer_timing.then(std::time::Instant::now);
        for (index, chunk) in scene.chunks.iter().enumerate() {
            let in_viewport = chunk.bounds.overlaps(&viewport);
            if !in_viewport {
                riode::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected=false reason=viewport bounds={:?}",
                        chunk.trace_owner, chunk.bounds,
                    ),
                );
                continue;
            }

            let (hits_damage, hits_stale) = if clear {
                (false, false)
            } else {
                let hits_damage = damage.rects().iter().any(|d| chunk.bounds.overlaps(d));
                let hits_stale = stale.iter().any(|s| {
                    let s_logical = ResolvedRect::new(
                        s.x / self.scale,
                        s.y / self.scale,
                        s.width / self.scale,
                        s.height / self.scale,
                    );
                    chunk.bounds.overlaps(&s_logical)
                });
                (hits_damage, hits_stale)
            };
            let selected = clear || hits_damage || hits_stale;
            if riode::runtime::frame_trace::enabled() {
                let (materials, glyphs, images) = chunk.commands.iter().fold(
                    (0usize, 0usize, 0usize),
                    |(materials, glyphs, images), cmd| match cmd {
                        riode::scene::SceneCommand::DrawSurface { .. } => {
                            (materials + 1, glyphs, images)
                        }
                        riode::scene::SceneCommand::DrawGlyphs { .. } => {
                            (materials, glyphs + 1, images)
                        }
                        riode::scene::SceneCommand::DrawImage { .. } => {
                            (materials, glyphs, images + 1)
                        }
                        _ => (materials, glyphs, images),
                    },
                );
                riode::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected={selected} clear={clear} damage={hits_damage} stale={hits_stale} fresh={} bounds={:?} clips={:?} draws=(mat:{materials},glyph:{glyphs},image:{images})",
                        chunk.trace_owner,
                        chunk.fresh,
                        chunk.bounds,
                        chunk.inherited_clips.iter().map(|c| c.rect).collect::<Vec<_>>(),
                    ),
                );
            }
            if !selected {
                continue;
            }

            let repaint_clips: Vec<Option<ResolvedRect>> = if clear {
                vec![None]
            } else {
                repaint
                    .rects()
                    .iter()
                    .filter_map(|rect| {
                        let clip = chunk.bounds.intersect(rect);
                        (!clip.is_empty()).then_some(Some(clip))
                    })
                    .collect()
            };
            for repaint_clip in repaint_clips {
                self.batch.begin_chunk();
                if let Some(clip) = repaint_clip.as_ref() {
                    self.batch.push_clip_device(clip);
                }
                for clip in chunk.inherited_clips.iter() {
                    self.batch.push_clip_device(&clip.rect);
                }

                let scale_q16 =
                    (crate::glyph::quantize_raster_scale(self.scale) * 16.0).round() as u16;
                let key = chunk_key(chunk, scale_q16, repaint_clip.as_ref());
                let cached = self.chunks.get(key, self.atlas.generation());
                if let Some(cached) = cached {
                    replay_cached_chunk(&mut self.batch, cached);
                } else {
                    let rect_start = self.batch.rect_verts.len();
                    let glyph_start = self.batch.glyph_verts.len();
                    let image_start = self.batch.image_verts.len();
                    let bind_start = self.batch.image_binds.len();
                    let op_start = self.batch.ops.len();
                    self.batch.emit_chunk(
                        &riode::scene::chunk_base(chunk),
                        &chunk.commands,
                        &self.raster,
                        &mut self.atlas,
                        &self.gpu.queue,
                        &self.gpu.device,
                        &mut self.images,
                        self.gpu.config.width,
                        self.gpu.config.height,
                    );
                    let cached = CachedChunk::new(
                        self.batch.rect_verts[rect_start..].to_vec(),
                        self.batch.glyph_verts[glyph_start..].to_vec(),
                        self.batch.image_verts[image_start..].to_vec(),
                        self.batch.image_binds[bind_start..].to_vec(),
                        self.batch.ops[op_start..]
                            .iter()
                            .map(|op| {
                                ChunkCache::localized(
                                    op,
                                    rect_start as u32,
                                    glyph_start as u32,
                                    image_start as u32,
                                    bind_start as u32,
                                )
                            })
                            .collect(),
                        self.atlas.generation(),
                        chunk.abs_origin,
                        self.scale,
                        true,
                    );
                    self.chunks.insert(key, cached);
                }
                for _ in chunk.inherited_clips.iter() {
                    self.batch.clip.pop();
                }
                if repaint_clip.is_some() {
                    self.batch.clip.pop();
                }
            }
        }
        let scene_build_ns = scene_build_started
            .map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64);

        // Resolve the frame's batched atlas uploads before anything submits:
        // every dirty glyph cell reaches the GPU in one write_texture.
        let _gpu_upload_probe = riode::runtime::semantic_probe(riode::runtime::Marker::GpuUpload);
        let upload_started = measure_renderer_timing.then(std::time::Instant::now);
        self.atlas.flush(&self.gpu.queue);

        let upload_bytes = self.upload_vertex_buffers();
        drop(_gpu_upload_probe);
        let upload_cpu_ns =
            upload_started.map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64);

        let encode_submit_started = measure_renderer_timing.then(std::time::Instant::now);
        let mut enc = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("riode-frame"),
            });
        let load_op = if clear {
            wgpu::LoadOp::Clear(to_wgpu_clear(base_color))
        } else {
            wgpu::LoadOp::Load
        };

        ScenePassExecutor {
            gpu: &self.gpu,
            pipes: &self.pipes,
            batch: &self.batch,
            buffers: &self.buffers,
            layers: &mut self.layers,
            materials: &mut self.materials,
            glyph_bg_linear: &self.glyph_bg_linear,
            glyph_bg_nearest: &self.glyph_bg_nearest,
            scale: self.scale,
            sw: self.gpu.config.width.max(1),
            sh: self.gpu.config.height.max(1),
        }
        .execute(&mut enc, load_op);

        if let Some(view) = present_view {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipes.blit_pipeline);
            pass.set_bind_group(0, &self.blit_bg, &[]);
            pass.draw(0..6, 0..1);
        }

        self.gpu.queue.submit(Some(enc.finish()));
        let encode_submit_cpu_ns = encode_submit_started
            .map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64);
        riode::runtime::frame_trace::event(
            "raster.end",
            format_args!(
                "ops={} rect_vertices={} glyph_vertices={} image_vertices={} upload_bytes={} chunk_cache_hits={} chunk_cache_misses={}",
                self.batch.ops.len(),
                self.batch.rect_verts.len(),
                self.batch.glyph_verts.len(),
                self.batch.image_verts.len(),
                upload_bytes,
                self.chunks.hits - cache_hits_before,
                self.chunks.misses - cache_misses_before,
            ),
        );
        Ok(riode::runtime::RendererCounters {
            scene_build_ns,
            upload_cpu_ns,
            encode_submit_cpu_ns,
            uploaded_bytes: Some(upload_bytes as u64),
            chunk_cache_hits: Some((self.chunks.hits - cache_hits_before) as u64),
            chunk_cache_misses: Some((self.chunks.misses - cache_misses_before) as u64),
            scene_ops: Some(self.batch.ops.len() as u64),
            rect_vertices: Some(self.batch.rect_verts.len() as u64),
            glyph_vertices: Some(self.batch.glyph_verts.len() as u64),
            image_vertices: Some(self.batch.image_verts.len() as u64),
        })
    }

    fn upload_vertex_buffers(&mut self) -> usize {
        let mut uploaded = 0;
        if !self.batch.rect_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_rect_cap(&self.gpu.device, self.batch.rect_verts.len() as u64);
            uploaded += write_dirty_bytes(
                &self.gpu.queue,
                &self.buffers.vert_buf,
                &mut self.rect_upload_shadow,
                bytemuck::cast_slice(&self.batch.rect_verts),
                grew,
            );
        }
        if !self.batch.glyph_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_glyph_cap(&self.gpu.device, self.batch.glyph_verts.len() as u64);
            uploaded += write_dirty_bytes(
                &self.gpu.queue,
                &self.buffers.glyph_buf,
                &mut self.glyph_upload_shadow,
                bytemuck::cast_slice(&self.batch.glyph_verts),
                grew,
            );
        }
        if !self.batch.image_verts.is_empty() {
            let grew = self
                .buffers
                .ensure_image_cap(&self.gpu.device, self.batch.image_verts.len() as u64);
            uploaded += write_dirty_bytes(
                &self.gpu.queue,
                &self.buffers.image_buf,
                &mut self.image_upload_shadow,
                bytemuck::cast_slice(&self.batch.image_verts),
                grew,
            );
        }
        let wh = [
            self.gpu.config.width as f32,
            self.gpu.config.height as f32,
            0.0,
            0.0,
        ];
        uploaded += write_dirty_bytes(
            &self.gpu.queue,
            &self.buffers.ortho_buf,
            &mut self.ortho_upload_shadow,
            bytemuck::cast_slice(&wh),
            false,
        );
        uploaded
    }

    #[instrument(skip_all)]
    pub fn render_frame(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<riode::runtime::RendererCounters, BackendError> {
        let surface = self
            .gpu
            .surface
            .as_ref()
            .expect("render_frame requires a presentation surface");
        let frame = match surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                surface.configure(&self.gpu.device, &self.gpu.config);
                surface
                    .get_current_texture()
                    .map_err(|e| BackendError::surface(format!("recovery failed: {e:?}")))?
            }
            Err(e) => return Err(BackendError::surface(format!("acquire failed: {e:?}"))),
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let renderer = self.render_scene_offscreen_inner(scene, base_color, damage, Some(&view))?;
        frame.present();
        Ok(renderer)
    }
}
