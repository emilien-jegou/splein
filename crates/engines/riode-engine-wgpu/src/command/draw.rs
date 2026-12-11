use std::sync::Arc;

use super::imports::*;

use super::{Batch, Op};

impl Batch {
    pub(super) fn emit_image_quad(
        &mut self,
        rect: &ResolvedRect,
        gpu: Arc<ImageGpu>,
        t: Transform,
        tint: Color,
        cut: Option<&ImageCut>,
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
        // The cut is stated against the node's box, in its own untransformed pixels: the quad is
        // whatever the fit made it, and a `cover` image paints past the corners it is cut by.
        let (cut_corners, cut_box) = match cut {
            Some(cut) => (
                cut.corners,
                [
                    cut.box_rect.width * 0.5,
                    cut.box_rect.height * 0.5,
                    cut.exponent,
                    1.0,
                ],
            ),
            None => ([0.0; 4], [0.0; 4]),
        };
        let start = counts::fitted(self.image_verts.len());
        for ((px, py), uv) in corners.into_iter().zip(uvs) {
            let p = t.transform_point(Point::new(px, py));
            let local = match cut {
                Some(cut) => [
                    px - (cut.box_rect.x + cut.box_rect.width * 0.5),
                    py - (cut.box_rect.y + cut.box_rect.height * 0.5),
                ],
                None => [0.0, 0.0],
            };
            self.image_verts.push(ImageVertex {
                pos: [p.x, p.y],
                uv,
                // The vertex colour is the pipeline's tint slot: rgb modulates the premultiplied
                // sample and alpha scales both channels, so one colour carries the tint and the
                // opacity together (`image.wgsl`). White is the identity.
                color: [tint.r, tint.g, tint.b, tint.a],
                local,
                cut: cut_corners,
                extent: cut_box,
            });
        }
        // One bind per distinct image, not one per draw.
        //
        // The bind is a texture and its view, so two draws of the same image name the same thing —
        // and while they named different slots the plan could not merge the pair, because its key
        // is the bind index. A tiled image therefore cost one draw per tile for no reason but book
        // keeping. The scan is linear and short: a frame binds one entry per distinct image.
        let bind = match self
            .image_binds
            .iter()
            .position(|existing| Arc::ptr_eq(existing, &gpu))
        {
            Some(index) => counts::fitted(index),
            None => {
                let index = counts::fitted(self.image_binds.len());
                self.image_binds.push(gpu);
                index
            }
        };
        self.ops.push(Op::Images {
            start,
            count: 6,
            scissor: self.clip.current(),
            bind,
        });
    }

    pub(crate) fn emit_damage_base(
        &mut self,
        damage: &riode_core::render::DamageRegion,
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
                    start: counts::fitted(self.rect_verts.len()) - 6,
                    count: 6,
                }),
            }
        }
    }

    /// Appends one device-space quad to the rect vertex buffer without
    /// emitting an op. Only `emit_base_rect_dev` may turn these vertices into
    /// a draw; layer clears must stay op-less so they never touch the parent.
    pub(crate) fn push_rect_dev(&mut self, r: &ResolvedRect, base: Color) -> bool {
        let (x0, y0) = (r.x, r.y);
        let (x1, y1) = (r.x + r.width, r.y + r.height);
        if x1 <= x0 || y1 <= y0 {
            return false;
        }
        let lin = base.to_linear();
        // Persistent target is premultiplied linear.
        let c = [lin.r * lin.a, lin.g * lin.a, lin.b * lin.a, lin.a];
        for (px, py) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
            self.rect_verts.push(RectVertex {
                pos: [px, py],
                color: c,
            });
        }
        true
    }

    /// Emits a base fill op drawn immediately into the currently open target.
    /// Never use for layer-target clears: the op runs before `BeginLayer` and
    /// would erase the parent region under the layer.
    pub(crate) fn emit_base_rect_dev(&mut self, r: &ResolvedRect, base: Color) {
        if !self.push_rect_dev(r, base) {
            return;
        }
        let extend = match self.ops.last_mut() {
            Some(Op::BaseQuads { count, .. }) => Some(count),
            _ => None,
        };
        match extend {
            Some(n) => *n += 6,
            None => self.ops.push(Op::BaseQuads {
                start: counts::fitted(self.rect_verts.len()) - 6,
                count: 6,
            }),
        }
    }
}
