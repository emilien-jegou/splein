use std::sync::Arc;

use super::imports::*;

use super::{Batch, RunSegment};

impl Batch {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_text(
        &mut self,
        origin: &Point,
        run: &Arc<riode::scene::GlyphRun>,
        color: Color,
        raster: &GlyphRasterizer,
        atlas: &mut GlyphAtlas,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        t: Transform,
        op: f32,
        shadow: Option<&GlyphShadow>,
    ) {
        let lin = color.to_linear();
        let a = (lin.a * op).clamp(0.0, 1.0);
        let c = [lin.r, lin.g, lin.b, a];
        let Some(shadow) = shadow else {
            self.emit_unshadowed_text(origin, run, raster, atlas, device, queue, t, c);
            return;
        };
        self.emit_shadowed_text(origin, run, raster, atlas, device, queue, t, c, op, shadow);
    }

    /// A run without a shadow takes the exact pre-blur-stage path: no
    /// offscreen allocation, no extra pass.
    #[allow(clippy::too_many_arguments)]
    fn emit_unshadowed_text(
        &mut self,
        origin: &Point,
        run: &Arc<riode::scene::GlyphRun>,
        raster: &GlyphRasterizer,
        atlas: &mut GlyphAtlas,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        t: Transform,
        c: [f32; 4],
    ) {
        if c[3] <= 0.0 {
            return;
        }
        self.emit_run_pass(origin, run, raster, atlas, device, queue, t, c, (0.0, 0.0));
    }

    /// A run with a shadow: the sharp pass, then one op per shadow layer,
    /// then the rotation that puts the shadow ops under the sharp ones.
    #[allow(clippy::too_many_arguments)]
    fn emit_shadowed_text(
        &mut self,
        origin: &Point,
        run: &Arc<riode::scene::GlyphRun>,
        raster: &GlyphRasterizer,
        atlas: &mut GlyphAtlas,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        t: Transform,
        c: [f32; 4],
        op: f32,
        shadow: &GlyphShadow,
    ) {
        // Shadow layers paint first, under the sharp run. The sharp run's
        // vertices double as the blur stage's coverage source, so they are
        // pushed first and the shadow ops rotated before them — the pixel
        // order stays shadow-under-text. Even a transparent fill paints its
        // shadow (CSS `text-shadow` semantics).
        let ops_at = self.ops.len();
        let sharp_start = counts::fitted(self.glyph_verts.len());
        let segments =
            self.emit_run_pass(origin, run, raster, atlas, device, queue, t, c, (0.0, 0.0));
        let sharp_op_count = self.ops.len() - ops_at;
        let sharp = (sharp_start, counts::fitted(self.glyph_verts.len()).saturating_sub(sharp_start));
        let run_id = crate::text_shadow::run_identity(run, origin);
        for layer in shadow.layers.iter().rev() {
            match crate::text_shadow::stage_of(layer) {
                crate::text_shadow::ShadowStage::Skip => {
                    // `none` and any zero-offset/zero-blur layer: the
                    // silhouette itself, exactly under the run — nothing to
                    // paint, and painting it would darken the backdrop.
                }
                crate::text_shadow::ShadowStage::Blur => {
                    self.emit_soft_shadow_layer(
                        run_id,
                        sharp,
                        &segments,
                        layer,
                        &shadow.color,
                        atlas,
                        device,
                        queue,
                        op,
                    );
                }
                crate::text_shadow::ShadowStage::OffsetCopy => {
                    let c = shadow_layer_color(&shadow.color, layer.opacity, op);
                    self.emit_run_pass(
                        origin,
                        run,
                        raster,
                        atlas,
                        device,
                        queue,
                        t,
                        c,
                        (layer.dx * self.scale, layer.dy * self.scale),
                    );
                }
            }
        }
        if sharp_op_count > 0 && self.ops.len() > ops_at + sharp_op_count {
            self.ops[ops_at..].rotate_left(sharp_op_count);
        }
    }

    /// One pass over the run's glyphs: atlas the coverage, push the quads.
    ///
    /// `offset_dev` is the layer's device-px offset — a shadow layer's dx/dy
    /// scaled by the frame's `dpr` — applied to every pen position before the
    /// placement transform, so a shadow layer is the run drawn offset and
    /// tinted, exactly the CSS `text-shadow` shape. Returns the contiguous
    /// same-page vertex segments it produced, for the blur stage to replay.
    #[allow(clippy::too_many_arguments)]
    fn emit_run_pass(
        &mut self,
        origin: &Point,
        run: &Arc<riode::scene::GlyphRun>,
        raster: &GlyphRasterizer,
        atlas: &mut GlyphAtlas,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        t: Transform,
        c: [f32; 4],
        offset_dev: (f32, f32),
    ) -> Vec<RunSegment> {
        // The raster scale is what the coverage is rasterized *at*, so it has to include the
        // placement's own scale — a run drawn 2x is 2x the device pixels per logical pixel, and a
        // device-scale raster stretched over it is half the resolution it should have. The
        // transform's uniform magnitude is the area-preserving part of the matrix (`sqrt|det|`),
        // which leaves rotation and shear at 1 and a 2x scale at 2.
        let raster_scale = raster_scale(self.scale, t);
        let q = quantize_raster_scale(raster_scale);
        let sq16 = texel::q16(q);

        // Screen-space motion inference, sharp pass only: a shadow layer's
        // placement quantization follows the sharp run's, so only offset (0,0)
        // updates the tracking (and the hash keyed by run identity).
        let sharp = offset_dev == (0.0, 0.0);
        let run_id = (Arc::as_ptr(run) as u64)
            ^ ((origin.x.to_bits() as u64) << 32)
            ^ (origin.y.to_bits() as u64);
        let is_moving_y = self.track_text_motion(run_id, run, t.transform_point(*origin).y, sharp);

        // One op per contiguous same-page segment, instead of one per glyph.
        // `push_glyph_run` needs the vertex end to be the segment end, so a
        // page change flushes before the next glyph's vertices are appended.
        let mut segment: Option<(usize, u16)> = None;
        let mut segments: Vec<RunSegment> = Vec::new();
        for line in run.lines.iter() {
            for g in line.glyphs.iter() {
                let font = match run.fonts.get(g.font as usize) {
                    Some(font) => font,
                    None => continue,
                };
                let pen_x = origin.x + g.x + line.align_offset;
                let pen_y = origin.y + g.y;
                let placed = t.transform_point(Point::new(pen_x, pen_y));
                let placed = Point::new(placed.x + offset_dev.0, placed.y + offset_dev.1);
                let (bx, qx) = quantize_quarter(placed.x);
                let fx = placed.x - bx as f32;

                // Moving text uses 4x4 (Y quarters); stationary text uses 4x1 (Y snapped to 0)
                let (qy, fy) = if is_moving_y {
                    let (by, qy) = quantize_y(placed.y);
                    (qy, placed.y - by as f32)
                } else {
                    let by = texel::pixel(placed.y, Rounding::Nearest);
                    (0u8, placed.y - by as f32)
                };

                let phase = qx | (qy << 2);
                // The glyph's own size, not the line's: a line may mix sized runs.
                let atlas_key = GlyphRasterizer::atlas_key(font, g.id, g.size);
                let mut rastered: Option<(AtlasEntry, i32, i32)> = None;
                raster.raster_exact_scaled(
                    font,
                    g.id,
                    g.size,
                    qx,
                    qy,
                    raster_scale,
                    &mut |bmp: Option<crate::glyph::GlyphBitmap>| {
                        let Some(out) = bmp.and_then(|b| {
                            if b.width == 0 || b.height == 0 {
                                return None;
                            }
                            let entry = atlas.get(atlas_key, phase, sq16).or_else(|| {
                                atlas.insert_from_coverage(
                                    device, queue, atlas_key, phase, sq16, b.width, b.height,
                                    b.data,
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
                self.atlas_slots.push((e.page, atlas_key.0, phase, sq16));
                let vert_start = self.glyph_verts.len();
                if let Some((start, page)) = segment {
                    if page != e.page {
                        self.push_glyph_run(counts::fitted(vert_start - start), true, page);
                        segments.push(RunSegment {
                            vert_start: counts::fitted(start),
                            vert_count: counts::fitted(vert_start - start),
                            page,
                        });
                        segment = None;
                    }
                }
                if segment.is_none() {
                    segment = Some((vert_start, e.page));
                }
                for (pos, uv) in glyph_quad(e, bl, bt, (pen_x, pen_y), (fx, fy), self.scale, q, t) {
                    self.glyph_verts.push(GlyphVertex { pos, uv, color: c });
                }
            }
        }
        if let Some((start, page)) = segment {
            self.push_glyph_run(counts::fitted(self.glyph_verts.len() - start), true, page);
            segments.push(RunSegment {
                vert_start: counts::fitted(start),
                vert_count: counts::fitted(self.glyph_verts.len() - start),
                page,
            });
        }
        segments
    }
}

/// A shadow layer's vertex colour: the shadow colour's linear form, alpha
/// scaled by the layer's own opacity and the run's paint opacity.
fn shadow_layer_color(color: &Color, opacity: f32, op: f32) -> [f32; 4] {
    let lin = color.to_linear();
    let a = (lin.a * opacity * op).clamp(0.0, 1.0);
    [lin.r, lin.g, lin.b, a]
}

/// The placement's uniform scale, clamped so one huge transform cannot ask the atlas for a
/// billboard-sized raster.
///
/// `sqrt|det|` is the area-preserving magnitude: rotation and shear leave it at 1 (they stretch
/// coverage without needing more of it), a uniform 2x gives 2, and a non-uniform 2x/1x gives
/// `sqrt 2` — a compromise the raster cannot do better on, since one bitmap serves both axes.
/// The clamp is a memory bound, not a quality one: above 4x the raster stops growing, so a run
/// scaled to 10x is stretched from a 4x raster rather than rasterized at 10x.
pub(super) fn raster_scale(device: f32, t: Transform) -> f32 {
    let det = (t.a * t.d - t.b * t.c).abs();
    let uniform = if det.is_finite() { det.sqrt() } else { 1.0 };
    device * uniform.clamp(0.25, 4.0)
}

/// Builds the six vertices of one atlas glyph quad, in device space.
#[allow(clippy::too_many_arguments)]
fn glyph_quad(
    entry: AtlasEntry,
    left: i32,
    top: i32,
    pen: (f32, f32),
    frac: (f32, f32),
    device: f32,
    raster: f32,
    t: Transform,
) -> [([f32; 2], [f32; 2]); 6] {
    let (pen_x, pen_y) = pen;
    // The bitmap's pixels are *raster* px (`entry.w` of them per logical px of glyph), while the
    // subpixel residual the phase did not absorb is a *device* px offset. Converting the residual
    // into raster px before subtracting is what keeps the two from being mixed when the placement's
    // scale makes them differ — at a 2x placement they differ by 2.
    let (fx, fy) = (frac.0 * (raster / device), frac.1 * (raster / device));
    let (bw, bh) = (entry.w as f32 / raster, entry.h as f32 / raster);
    let lx0 = pen_x + (left as f32 - fx) / raster;
    let ly0 = pen_y - (top as f32 + fy) / raster;
    let corners = [
        (lx0, ly0, entry.u0, entry.v0),
        (lx0 + bw, ly0, entry.u1, entry.v0),
        (lx0, ly0 + bh, entry.u0, entry.v1),
        (lx0 + bw, ly0 + bh, entry.u1, entry.v1),
    ];
    let q: [([f32; 2], [f32; 2]); 4] = corners.map(|(x, y, u, v)| {
        let pt = t.transform_point(Point::new(x, y));
        ([pt.x, pt.y], [u, v])
    });
    [q[0], q[1], q[2], q[1], q[3], q[2]]
}
