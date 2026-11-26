use std::sync::Arc;

use super::imports::*;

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
        device: &wgpu::Device,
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

        // One op per contiguous same-page segment, instead of one per glyph.
        // `push_glyph_run` needs the vertex end to be the segment end, so a
        // page change flushes before the next glyph's vertices are appended.
        let mut segment: Option<(usize, u16)> = None;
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
                        self.push_glyph_run((vert_start - start) as u32, true, page);
                        segment = None;
                    }
                }
                if segment.is_none() {
                    segment = Some((vert_start, e.page));
                }
                for (pos, uv) in glyph_quad(e, bl, bt, (pen_x, pen_y), (fx, fy), q, t) {
                    self.glyph_verts.push(GlyphVertex { pos, uv, color: c });
                }
            }
        }
        if let Some((start, page)) = segment {
            self.push_glyph_run((self.glyph_verts.len() - start) as u32, true, page);
        }
    }
}

/// Builds the six vertices of one atlas glyph quad, in device space.
#[allow(clippy::too_many_arguments)]
fn glyph_quad(
    entry: AtlasEntry,
    left: i32,
    top: i32,
    pen: (f32, f32),
    frac: (f32, f32),
    scale: f32,
    t: Transform,
) -> [([f32; 2], [f32; 2]); 6] {
    let (pen_x, pen_y) = pen;
    let (fx, fy) = frac;
    let (bw, bh) = (entry.w as f32 / scale, entry.h as f32 / scale);
    let lx0 = pen_x + (left as f32 - fx) / scale;
    let ly0 = pen_y - (top as f32 + fy) / scale;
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
