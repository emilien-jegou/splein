use std::sync::Arc;

use riode::foundation::{Color, Point, Transform};
use riode::scene::quantize_quarter;

use crate::glyph::atlas::{AtlasEntry, GlyphAtlas};
use crate::glyph::raster::GlyphRasterizer;
use crate::glyph::{quantize_raster_scale, quantize_y};
use crate::pipeline::GlyphVertex;

use super::Batch;

impl Batch {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_text(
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
                self.atlas_slots.push((atlas_key.0, phase, sq16));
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
}
