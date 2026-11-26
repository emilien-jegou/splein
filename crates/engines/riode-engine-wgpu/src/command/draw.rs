use std::sync::Arc;

use riode::foundation::{Color, Point, ResolvedRect, Transform};

use crate::image::ImageGpu;
use crate::pipeline::{ImageVertex, RectVertex};

use super::{Batch, Op};

impl Batch {
    pub(super) fn emit_image_quad(
        &mut self,
        rect: &ResolvedRect,
        gpu: Arc<ImageGpu>,
        t: Transform,
        op: f32,
    ) {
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

    pub fn emit_damage_base(
        &mut self,
        damage: &riode::foundation::DamageRegion,
        scale: f32,
        base: Color,
    ) {
        let lin = base.to_linear();
        // Persistent target is premultiplied linear.
        let c = [lin.r * lin.a, lin.g * lin.a, lin.b * lin.a, lin.a];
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
        let c = [lin.r * lin.a, lin.g * lin.a, lin.b * lin.a, lin.a];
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
