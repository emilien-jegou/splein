// Single responsibility: SceneCommand -> batched layer, glyph and image vertex emission.

use crate::glyph::raster::GlyphRasterizer;
use crate::glyph::{quantize_raster_scale, quantize_y};
use riode::foundation::{Color, Geo, LayerPaint, Point, ResolvedRect, Transform};
use riode::scene::command::SceneCommand;
use riode::scene::{
    quantize_quarter, PlacedClip, PlacedGlyphs, PlacedImage, PlacedLayer, PlacedMaterial, SceneSink,
};
use std::sync::Arc;

use crate::clip::ClipStack;
use crate::glyph::atlas::{AtlasEntry, GlyphAtlas};
use crate::image::ImageGpu;
use crate::pipeline::{GlyphVertex, ImageVertex, RectVertex};

/// One draw op over the base, glyph, image, or layer-composite vertex buffers.
#[derive(Clone)]
pub enum Op {
    /// Opaque base-color quads repainting the damaged area on partial
    /// frames. Always emitted first; drawn with blending disabled so they
    /// replace stale pixels instead of blending over them.
    BaseQuads { start: u32, count: u32 },
    /// One textured quad; `bind` indexes the batch's `image_binds`
    /// (each image has its own texture, so ops never merge).
    Images {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
        bind: u32,
    },
    /// A non-isolated material chain stamped as one composed-shader draw
    /// straight into the current pass. The layer pair (`BeginLayer`/
    /// `EndLayer`) is reserved for chains whose semantics demand isolation.
    SurfaceDirect {
        region: ResolvedRect,
        underlay_region: ResolvedRect,
        paint: LayerPaint,
        scissor: Option<ResolvedRect>,
    },
    Glyphs {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
        /// True when the current transform needs bilinear filtering
        /// (scale/skew/rotation); translation-only uses nearest.
        linear: bool,
    },
    /// Opens an offscreen layer carrying the node's paint bundle.
    BeginLayer {
        region: ResolvedRect,
        surface_region: ResolvedRect,
        paint: LayerPaint,
    },
    /// Closes the innermost layer: draws overlay before close, and
    /// composites through the effect shader onto the parent.
    EndLayer {
        start: u32,
        count: u32,
        scissor: Option<ResolvedRect>,
        region: ResolvedRect,
        surface_region: ResolvedRect,
        paint: LayerPaint,
    },
}

/// One open layer, emission-side: the offscreen region and its paint bundle.
/// `empty` marks a degenerate (zero-area) layer: no ops are emitted for it,
/// begin or end, so the op stream stays balanced and the executor's layer
/// stack stays in sync. Without this, a zero-area layer (e.g. an invisible
/// scrollbar thumb at scroll rest) opened a dangling executor entry that
/// never composited — blanking every frame after the first.
struct LayerStackEntry {
    region: ResolvedRect,
    surface_region: ResolvedRect,
    paint: LayerPaint,
    empty: bool,
}

/// Emission context: batched verts + ordered ops.
use rustc_hash::FxHashMap;
pub struct Batch {
    pub clip: ClipStack,
    pub rect_verts: Vec<RectVertex>,
    pub glyph_verts: Vec<GlyphVertex>,
    pub image_verts: Vec<ImageVertex>,
    pub image_binds: Vec<Arc<ImageGpu>>,
    pub ops: Vec<Op>,
    scale: f32,
    barrier: bool,
    layer_stack: Vec<LayerStackEntry>,
    /// Screen-space Y tracking per text run: (last_screen_y, last_frame)
    text_motion: FxHashMap<u64, (f32, u64)>,
    frame: u64,
}

impl Batch {
    pub fn new() -> Self {
        Self {
            clip: ClipStack::default(),
            rect_verts: Vec::with_capacity(1024),
            glyph_verts: Vec::with_capacity(1024),
            image_verts: Vec::with_capacity(256),
            image_binds: Vec::new(),
            ops: Vec::new(),
            scale: 1.0,
            barrier: false,
            layer_stack: Vec::new(),
            text_motion: FxHashMap::default(),
            frame: 0,
        }
    }

    pub fn set_scale(&mut self, dsf: f32) {
        self.scale = dsf.clamp(0.5, 4.0);
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn reset(&mut self) {
        self.frame += 1;
        let current_frame = self.frame;
        // Prune offscreen/dropped text runs older than 2 frames
        self.text_motion
            .retain(|_, (_, f)| current_frame.saturating_sub(*f) <= 2);

        self.clip.reset();
        self.rect_verts.clear();
        self.glyph_verts.clear();
        self.image_verts.clear();
        self.image_binds.clear();
        self.ops.clear();
        self.barrier = false;
        if !self.layer_stack.is_empty() {
            tracing::warn!(
                "riode-wgpu: {} unclosed filter layer(s) at frame end (unbalanced BeginLayer/EndLayer)",
                self.layer_stack.len()
            );
            self.layer_stack.clear();
        }
    }

    pub fn begin_chunk(&mut self) {
        self.barrier = true;
    }

    fn device_tx(&self, t: &Transform) -> Transform {
        Transform::from_scale(self.scale, self.scale).multiply(t)
    }

    pub fn push_clip_device(&mut self, rect: &ResolvedRect) {
        let s = self.scale;
        self.clip.push(&ResolvedRect::new(
            rect.x * s,
            rect.y * s,
            rect.width * s,
            rect.height * s,
        ));
    }

    pub fn push_clip_local(&mut self, rect: &ResolvedRect, t: Transform) {
        let mut x0 = f32::INFINITY;
        let mut y0 = f32::INFINITY;
        let mut x1 = f32::NEG_INFINITY;
        let mut y1 = f32::NEG_INFINITY;
        for (x, y) in [
            (rect.x, rect.y),
            (rect.x + rect.width, rect.y),
            (rect.x, rect.y + rect.height),
            (rect.x + rect.width, rect.y + rect.height),
        ] {
            let p = t.transform_point(Point::new(x, y));
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        self.clip
            .push(&riode::scene::integerize_damage(&ResolvedRect::new(
                x0,
                y0,
                x1 - x0,
                y1 - y0,
            )));
    }

    fn emit_image_quad(&mut self, rect: &ResolvedRect, gpu: Arc<ImageGpu>, t: Transform, op: f32) {
        if rect.width <= 0.0 || rect.height <= 0.0 || gpu.w == 0 || gpu.h == 0 {
            return;
        }
        let corners = [
            (rect.x, rect.y),
            (rect.x + rect.width, rect.y),
            (rect.x, rect.y + rect.height),
            (rect.x + rect.width, rect.y),
            (rect.x + rect.width, rect.y + rect.height),
            (rect.x, rect.y + rect.height),
        ];
        let uvs = [
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        let start = self.image_verts.len() as u32;
        for ((px, py), uv) in corners.into_iter().zip(uvs) {
            let p = t.transform_point(Point::new(px, py));
            self.image_verts.push(ImageVertex {
                pos: [p.x, p.y],
                uv,
                color: [1.0, 1.0, 1.0, op],
            });
        }
        let bind = self.image_binds.len() as u32;
        self.image_binds.push(gpu);
        self.ops.push(Op::Images {
            start,
            count: 6,
            scissor: self.clip.current(),
            bind,
        });
    }

    fn push_glyph_run(&mut self, count: u32, linear: bool) {
        let sc = self.clip.current();
        let fresh = std::mem::replace(&mut self.barrier, false);
        let extend = match self.ops.last_mut() {
            Some(Op::Glyphs {
                count: c,
                scissor: s,
                linear: l,
                ..
            }) if *s == sc && *l == linear && !fresh => Some(c),
            _ => None,
        };
        match extend {
            Some(c) => *c += count,
            None => self.ops.push(Op::Glyphs {
                start: self.glyph_verts.len() as u32 - count,
                count,
                scissor: sc,
                linear,
            }),
        }
    }

    pub fn emit_damage_base(
        &mut self,
        damage: &riode::foundation::DamageRegion,
        scale: f32,
        base: Color,
    ) {
        let lin = base.to_linear();
        let c = [lin.r, lin.g, lin.b, lin.a];
        for r in damage.rects() {
            let (x0, y0) = (r.x * scale, r.y * scale);
            let (x1, y1) = ((r.x + r.width) * scale, (r.y + r.height) * scale);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            for (px, py) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
                self.rect_verts.push(RectVertex {
                    pos: [px, py],
                    color: c,
                });
            }
            let extend = match self.ops.last_mut() {
                Some(Op::BaseQuads { count, .. }) => Some(count),
                _ => None,
            };
            match extend {
                Some(n) => *n += 6,
                None => self.ops.push(Op::BaseQuads {
                    start: self.rect_verts.len() as u32 - 6,
                    count: 6,
                }),
            }
        }
    }

    pub fn emit_base_rect_dev(&mut self, r: &ResolvedRect, base: Color) {
        let (x0, y0) = (r.x, r.y);
        let (x1, y1) = (r.x + r.width, r.y + r.height);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let lin = base.to_linear();
        let c = [lin.r, lin.g, lin.b, lin.a];
        for (px, py) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
            self.rect_verts.push(RectVertex {
                pos: [px, py],
                color: c,
            });
        }
        let extend = match self.ops.last_mut() {
            Some(Op::BaseQuads { count, .. }) => Some(count),
            _ => None,
        };
        match extend {
            Some(n) => *n += 6,
            None => self.ops.push(Op::BaseQuads {
                start: self.rect_verts.len() as u32 - 6,
                count: 6,
            }),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_text(
        &mut self,
        origin: &Point,
        run: &Arc<riode::scene::GlyphRun>,
        color: Color,
        raster: &GlyphRasterizer,
        atlas: &mut GlyphAtlas,
        queue: &wgpu::Queue,
        t: Transform,
        op: f32,
    ) {
        let lin = color.to_linear();
        let a = (lin.a * op).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let c = [lin.r, lin.g, lin.b, a];
        let q = quantize_raster_scale(self.scale);
        let sq16 = (q * 16.0).round() as u16;

        // Screen-space motion inference:
        // Hash the run identity (run pointer + local origin)
        let run_id = (Arc::as_ptr(run) as u64)
            ^ ((origin.x.to_bits() as u64) << 32)
            ^ (origin.y.to_bits() as u64);

        let screen_origin_y = t.transform_point(*origin).y;
        let current_frame = self.frame;

        let is_moving_y = match self.text_motion.get(&run_id) {
            Some(&(last_y, last_frame)) if last_frame + 1 == current_frame => {
                (screen_origin_y - last_y).abs() > 0.001
            }
            _ => false, // Stationary debut on first sight
        };
        self.text_motion
            .insert(run_id, (screen_origin_y, current_frame));

        for line in run.lines.iter() {
            for g in line.glyphs.iter() {
                let Some(font) = run.fonts.get(g.font as usize) else {
                    continue;
                };
                let pen_x = origin.x + g.x + line.align_offset;
                let pen_y = origin.y + g.y;
                let placed = t.transform_point(Point::new(pen_x, pen_y));
                let (bx, qx) = quantize_quarter(placed.x);
                let fx = placed.x - bx as f32;

                // Moving text uses 4x4 (Y quarters); stationary text uses 4x1 (Y snapped to 0)
                let (qy, fy) = if is_moving_y {
                    let (by, qy) = quantize_y(placed.y);
                    (qy, placed.y - by as f32)
                } else {
                    let by = placed.y.round() as i32;
                    (0u8, placed.y - by as f32)
                };

                let phase = qx | (qy << 2);
                let atlas_key = GlyphRasterizer::atlas_key(font, g.id, line.font_size);
                let mut rastered: Option<(AtlasEntry, i32, i32)> = None;
                raster.raster_exact_scaled(
                    font,
                    g.id,
                    line.font_size,
                    qx,
                    qy,
                    self.scale,
                    &mut |bmp: Option<crate::glyph::GlyphBitmap>| {
                        let Some(out) = bmp.and_then(|b| {
                            if b.width == 0 || b.height == 0 {
                                return None;
                            }
                            let entry = atlas.get(atlas_key, phase, sq16).or_else(|| {
                                atlas.insert_from_coverage(
                                    queue, atlas_key, phase, sq16, b.width, b.height, b.data,
                                )
                            })?;
                            Some((entry, b.left, b.top))
                        }) else {
                            return;
                        };
                        rastered = Some(out);
                    },
                );
                let Some((e, bl, bt)) = rastered else {
                    continue;
                };
                let (u0, v0) = (e.u0, e.v0);
                let (u1, v1) = (e.u1, e.v1);
                let (bw, bh) = (e.w as f32 / q, e.h as f32 / q);
                let lx0 = pen_x + (bl as f32 - fx) / q;
                let ly0 = pen_y - (bt as f32 + fy) / q;
                let corners = [
                    (lx0, ly0, u0, v0),
                    (lx0 + bw, ly0, u1, v0),
                    (lx0, ly0 + bh, u0, v1),
                    (lx0 + bw, ly0 + bh, u1, v1),
                ];
                let q_pts: [([f32; 2], [f32; 2]); 4] = corners.map(|(x, y, u, v)| {
                    let pt = t.transform_point(Point::new(x, y));
                    ([pt.x, pt.y], [u, v])
                });
                for i in [0usize, 1, 2, 1, 3, 2] {
                    self.glyph_verts.push(GlyphVertex {
                        pos: q_pts[i].0,
                        uv: q_pts[i].1,
                        color: c,
                    });
                }
                self.push_glyph_run(6, true);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_chunk(
        &mut self,
        base: &Transform,
        commands: &[SceneCommand],
        raster: &GlyphRasterizer,
        atlas: &mut GlyphAtlas,
        queue: &wgpu::Queue,
        device: &wgpu::Device,
        images: &mut crate::image::ImageCache,
        viewport_width: u32,
        viewport_height: u32,
    ) {
        let mut sink = WgpuSink {
            batch: self,
            raster,
            atlas,
            queue,
            device,
            images,
            viewport_width,
            viewport_height,
        };
        riode::scene::lower_chunk(commands, base, &mut sink);
    }
}

pub struct WgpuSink<'a> {
    pub batch: &'a mut Batch,
    pub raster: &'a GlyphRasterizer,
    pub atlas: &'a mut GlyphAtlas,
    pub queue: &'a wgpu::Queue,
    pub device: &'a wgpu::Device,
    pub images: &'a mut crate::image::ImageCache,
    pub viewport_width: u32,
    pub viewport_height: u32,
}

/// Transforms a rect's four corners and returns their device-space bounding
/// box — the layer region used by both `begin_layer` and `end_layer`.
fn transform_region(t: Transform, rect: &ResolvedRect) -> ResolvedRect {
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for (px, py) in [
        (rect.x, rect.y),
        (rect.x + rect.width, rect.y),
        (rect.x, rect.y + rect.height),
        (rect.x + rect.width, rect.y + rect.height),
    ] {
        let p = t.transform_point(Point::new(px, py));
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    ResolvedRect::new(x0, y0, x1 - x0, y1 - y0)
}

impl SceneSink for WgpuSink<'_> {
    fn push_clip(&mut self, clip: &PlacedClip) {
        let t = self.batch.device_tx(&clip.transform);
        self.batch.push_clip_local(&clip.rect, t);
    }

    fn pop_clip(&mut self) {
        self.batch.clip.pop();
    }

    fn begin_layer(&mut self, layer: &PlacedLayer) {
        let t = self.batch.device_tx(&layer.transform);
        let surface_region = transform_region(t, &layer.rect);
        let region = underlay_region(t, &layer.rect, &layer.paint);

        // A degenerate (zero-area) layer paints nothing and cannot isolate
        // children meaningfully: emit no ops at all, but keep the stack entry
        // so the matching end_layer stays balanced.
        if region.width <= 0.0 || region.height <= 0.0 {
            self.batch.layer_stack.push(LayerStackEntry {
                region,
                surface_region,
                paint: layer.paint.clone(),
                empty: true,
            });
            return;
        }

        self.batch.ops.push(Op::BeginLayer {
            region,
            surface_region,
            paint: layer.paint.clone(),
        });
        self.batch.layer_stack.push(LayerStackEntry {
            region,
            surface_region,
            paint: layer.paint.clone(),
            empty: false,
        });
    }

    fn end_layer(&mut self) {
        let Some(entry) = self.batch.layer_stack.pop() else {
            return;
        };
        // Degenerate layer: its begin emitted no op, so emit none here either.
        if entry.empty {
            return;
        }
        let region = entry.region;
        let surface_region = entry.surface_region;
        let scissor = self.batch.clip.current();

        let (x0, y0, x1, y1) = if entry.paint.composite.is_some() {
            (
                0.0,
                0.0,
                self.viewport_width as f32,
                self.viewport_height as f32,
            )
        } else {
            (
                region.x,
                region.y,
                region.x + region.width,
                region.y + region.height,
            )
        };

        let start = self.batch.rect_verts.len() as u32;
        for (px, py) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
            self.batch.rect_verts.push(RectVertex {
                pos: [px, py],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        let count = self.batch.rect_verts.len() as u32 - start;
        self.batch.ops.push(Op::EndLayer {
            start,
            count,
            scissor,
            region: entry.region,
            surface_region,
            paint: entry.paint,
        });
    }

    fn image(&mut self, i: &PlacedImage) {
        if let Some(gpu) = self.images.get_or_insert(self.device, self.queue, i.image) {
            let t = self.batch.device_tx(&i.transform);
            self.batch.emit_image_quad(&i.rect, gpu, t, 1.0);
        }
    }

    fn material(&mut self, m: &PlacedMaterial) {
        let t = self.batch.device_tx(&m.transform);
        let region = transform_region(t, &m.rect);
        let underlay_region = underlay_region(t, &m.rect, &m.paint);
        // Degenerate region: nothing to stamp (mirrors the empty-layer rule).
        if region.width <= 0.0 || region.height <= 0.0 {
            return;
        }
        // Pixel-identical to the layer pair it replaces: the old path drew
        // the stamp scissored to the region, composited scissored to the
        // ancestor clip — the visible result is the intersection.
        let scissor = match self.batch.clip.current() {
            Some(clip) => Some(clip.intersect(&underlay_region)),
            None => Some(underlay_region),
        };
        self.batch.ops.push(Op::SurfaceDirect {
            region,
            underlay_region,
            paint: m.paint.clone(),
            scissor,
        });
    }

    fn glyphs(&mut self, t: &PlacedGlyphs) {
        // `emit_text` pushes one glyph run per glyph (merged while scissor and
        // chunk are unchanged). Pushing the placement's total again here would
        // extend the last op to 2× its vertex range, making it draw the NEXT
        // placement's glyphs with this placement's scissor.
        let tx = self.batch.device_tx(&t.transform);
        self.batch.emit_text(
            &t.origin,
            t.run,
            t.color,
            self.raster,
            self.atlas,
            self.queue,
            tx,
            1.0,
        );
    }
}

fn underlay_region(tx: Transform, rect: &ResolvedRect, paint: &LayerPaint) -> ResolvedRect {
    let geo = Geo::new(rect.width, rect.height, [0.0; 4], 0.0);
    let [left, top, right, bottom] = paint.underlay_outsets(&geo);
    let expanded = ResolvedRect::new(
        rect.x - left,
        rect.y - top,
        rect.width + left + right,
        rect.height + top + bottom,
    );
    transform_region(tx, &expanded)
}

impl Default for Batch {
    fn default() -> Self {
        Self::new()
    }
}
