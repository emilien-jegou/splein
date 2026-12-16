use super::imports::*;

use super::{Batch, LayerStackEntry, Op};

impl Batch {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_chunk(
        &mut self,
        base: &Transform,
        revision: u64,
        layer_id: Option<riode_core::scene::command::LayerId>,
        commands: &[SceneCommand],
        resources: ChunkResources<'_>,
    ) {
        self.chunk_revision = revision;
        self.chunk_layer_id = layer_id;
        self.layer_ordinal = 0;
        let mut sink = WgpuSink {
            batch: self,
            raster: resources.raster,
            atlas: resources.atlas,
            queue: resources.queue,
            device: resources.device,
            images: resources.images,
        };
        riode_core::scene::lower_chunk(commands, base, &mut sink);
    }
}

pub(crate) struct ChunkResources<'a> {
    pub raster: &'a GlyphRasterizer,
    pub atlas: &'a mut GlyphAtlas,
    pub queue: &'a wgpu::Queue,
    pub device: &'a wgpu::Device,
    pub images: &'a mut crate::image::ImageCache,
}

struct WgpuSink<'a> {
    batch: &'a mut Batch,
    raster: &'a GlyphRasterizer,
    atlas: &'a mut GlyphAtlas,
    queue: &'a wgpu::Queue,
    device: &'a wgpu::Device,
    images: &'a mut crate::image::ImageCache,
}

/// Transforms a rect's four corners and returns their device-space bounding
/// box — the layer region used by both `begin_layer` and `end_layer`.
///
/// The box is then aligned to the device grid (`scene::snap::align_device_rect`): this is the rect a
/// box's paint is stamped into, so it is the one place snapping belongs. Layout is untouched — the
/// `ResolvedRect` a view resolved, its glyphs and its hit tests are all still continuous.
///
/// Every stamped placement goes through here — a material, a layer's region and its content, an
/// overlay chain — which is why "one box aligns once" holds for the whole box rather than for its
/// fill alone. Two placements deliberately do not: [`WgpuSink::image`] and [`WgpuSink::path`], whose
/// quads are sampled and tessellated in the continuous space they arrived in.
///
/// `command/sink_tests.rs` proves the grid this function lands on against a fractional box; the
/// rounding rule itself is core's to state.
pub(super) fn transform_region(t: Transform, rect: &ResolvedRect) -> ResolvedRect {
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
    riode_core::scene::align_device_rect(
        &ResolvedRect::builder()
            .x(x0)
            .y(y0)
            .width(x1 - x0)
            .height(y1 - y0)
            .build(),
    )
}

impl SceneSink for WgpuSink<'_> {
    fn push_clip(&mut self, clip: &PlacedClip) {
        let t = self.batch.device_tx(&clip.transform);
        self.batch.push_clip_local(&clip.rect, t, clip.axes);
    }

    fn pop_clip(&mut self) {
        self.batch.clip.pop();
    }

    fn begin_layer(&mut self, layer: &PlacedLayer) {
        let t = self.batch.device_tx(&layer.transform);
        // Compile already grew the coverage box by the paint outsets, so the
        // engine never re-derives them: one rect sizes the target and clears
        // it, the other resolves the shape geometry inside it.
        let content = transform_region(t, &layer.rect);
        let region = transform_region(t, &layer.extent);

        // A degenerate (zero-area) layer paints nothing and cannot isolate
        // children meaningfully: emit no ops at all, but keep the stack entry
        // so the matching end_layer stays balanced.
        if region.width <= 0.0 || region.height <= 0.0 {
            self.batch.layer_stack.push(LayerStackEntry {
                region,
                content,
                paint: layer.paint.clone(),
                empty: true,
            });
            return;
        }

        let clear_start = counts::fitted(self.batch.rect_verts.len());
        // Vertices only: the layer pass draws them into the layer target via
        // `clear_start..clear_start + clear_count`. An op here would run in
        // the parent before `BeginLayer` and erase the backdrop.
        self.batch.push_rect_dev(&region, Color::TRANSPARENT);
        let clear_count = counts::fitted(self.batch.rect_verts.len()) - clear_start;
        // Two ways a layer can be kept. Its *content* can be retained when nothing it reads lives
        // outside its own box — a plain layer's content is a function of its chunk and scale. A
        // backdrop reader cannot be kept that way (its capture and its effect run at `EndLayer`),
        // so what is retained for one is its finished composite; `end_layer` decides that, and
        // only a Normal landing makes it a copy rather than a re-composite.
        let plain = !layer.paint.reads_backdrop() && layer.paint.composite.is_none();
        let effect = layer.paint.composite.as_ref().is_some_and(|chain| {
            !chain.is_empty() && chain.landing() == riode_core::foundation::BlendMode::Normal
        });
        let own = self.batch.chunk_layer_id == Some(layer.id);
        let ordinal = self.batch.layer_ordinal;
        self.batch.layer_ordinal += 1;
        // A plain layer's *content* is retained only when the chunk is exactly that layer's
        // content: its content is a function of the chunk, and a nested one's is not the chunk.
        // A composite is different — it lands on a target of its own, so any layer with a
        // revisioned chunk is keyable, nested ones included, by (chunk, ordinal).
        let cacheable = self.batch.chunk_revision != 0 && ((plain && own) || effect);
        self.batch.ops.push(Op::BeginLayer {
            id: layer.id,
            region,
            content,
            // Read from the clip stack, which already holds the repaint clip: the layer's work is
            // bounded by it, so the executor can skip the layer outright when the two miss.
            scissor: self.batch.clip.current(),
            paint: layer.paint.clone(),
            fresh: self.batch.current_chunk_fresh,
            clear_start,
            clear_count,
            revision: self.batch.chunk_revision,
            ordinal,
            cacheable,
        });
        self.batch.layer_stack.push(LayerStackEntry {
            region,
            content,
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
        let content = entry.content;
        let scissor = self.batch.clip.current();

        let output = crate::layer_geometry::composite_output_bounds(
            &entry.paint,
            &region,
            &self.batch.viewport,
        );
        let (x0, y0) = (output.x, output.y);
        let (x1, y1) = (output.x + output.width, output.y + output.height);

        let start = counts::fitted(self.batch.rect_verts.len());
        for (px, py) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
            self.batch.rect_verts.push(RectVertex {
                pos: [px, py],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        let count = counts::fitted(self.batch.rect_verts.len()) - start;
        self.batch.ops.push(Op::EndLayer {
            start,
            count,
            scissor,
            region: entry.region,
            content,
            paint: entry.paint,
        });
    }

    fn image(&mut self, i: &PlacedImage) {
        if let Some(gpu) = self.images.get_or_insert(self.device, self.queue, i.image) {
            let t = self.batch.device_tx(&i.transform);
            self.batch
                .emit_image_quad(&i.rect, gpu, t, i.tint, i.cut.as_ref());
        }
    }

    /// A mutable handle: the texture is keyed by the handle, and only a newer frame is uploaded.
    ///
    /// This override is the difference the type exists for. The trait's default would hand the current
    /// frame to `image()`, whose identity is its bytes — a new texture, a new bind group and a mip
    /// chain per frame. Here the texture is created once and every later frame is one
    /// `write_texture` into it.
    fn scene_image(&mut self, s: &PlacedSceneImage) {
        if let Some(gpu) = self.images.scene(self.device, self.queue, s.image) {
            let t = self.batch.device_tx(&s.transform);
            self.batch
                .emit_image_quad(&s.rect, gpu, t, s.tint, s.cut.as_ref());
        }
    }

    fn path(&mut self, p: &PlacedPath) {
        // Tessellate in path coordinates, transform to device px, stamp as
        // one op. Fill first, then the stroke ribbon on top: a path with both
        // paints in order, like the SVG painting model.
        let t = self.batch.device_tx(&p.transform);
        let to_vertex = |v: [f32; 2], color: Color| {
            let pt = t.transform_point(Point::new(v[0], v[1]));
            let lin = color.to_linear();
            // The persistent target is premultiplied linear (see `push_rect_dev`).
            RectVertex {
                pos: [pt.x, pt.y],
                color: [lin.r * lin.a, lin.g * lin.a, lin.b * lin.a, lin.a],
            }
        };
        let mut tris: Vec<RectVertex> = Vec::new();
        // Fill tolerance in path units: the path is authored in logical px,
        // and the transform scales it to device — half a device pixel is the
        // flattening nobody can see.
        let tolerance = 0.5 / self.batch.scale.max(f32::EPSILON);
        // A shape the document left unfilled is not tessellated at all: the fill pass is what an
        // `Option` here buys, and an icon set is mostly strokes.
        if let Some(fill) = p.fill {
            for v in fill_triangles(p.path.as_ref(), tolerance, FillRule::NonZero) {
                tris.push(to_vertex(v, fill));
            }
        }
        if let Some(stroke) = p.stroke {
            // A dash pattern cuts the ribbon by length; a solid stroke is the
            // same walk with one unbroken on-span.
            // The width, the phase, the cap and the join are all in the path's own units here: the
            // transform below is what turns them into device pixels, so a dashed rule is as crisp at
            // 2x as a solid one, and a corner is as round.
            let ribbon = Ribbon::new(tolerance, stroke.width)
                .capped(stroke.cap)
                .joined(stroke.join)
                .phased(stroke.offset);
            let stamped = if stroke.dash_len == 0 {
                stroke_triangles(p.path.as_ref(), ribbon)
            } else {
                stroke_triangles_dashed(p.path.as_ref(), ribbon, stroke.pattern())
            };
            for v in stamped {
                tris.push(to_vertex(v, stroke.color));
            }
        }
        self.batch.push_path(&tris);
    }

    fn material(&mut self, m: &PlacedMaterial) {
        let t = self.batch.device_tx(&m.transform);
        let region = transform_region(t, &m.extent);
        let content = transform_region(t, &m.rect);
        // Degenerate region: nothing to stamp (mirrors the empty-layer rule).
        if region.width <= 0.0 || region.height <= 0.0 {
            return;
        }
        // Pixel-identical to the layer pair it replaces: the old path drew
        // the stamp scissored to the region, composited scissored to the
        // ancestor clip — the visible result is the intersection.
        let scissor = match self.batch.clip.current() {
            Some(clip) => Some(clip.intersect(&region)),
            None => Some(region),
        };
        // One draw, or a placement on the previous one: the fold decides, with the program in hand
        // (see `batch/fold.rs`). Everything above stays the same either way — a box that joins a
        // run is still its own box, its own scissor test and its own placement.
        self.batch
            .push_surface(region, content, m.paint.clone(), scissor);
    }

    fn after_children(&mut self, m: &PlacedMaterial) {
        let t = self.batch.device_tx(&m.transform);
        let region = transform_region(t, &m.extent);
        if region.width <= 0.0 || region.height <= 0.0 {
            return;
        }
        let scissor = match self.batch.clip.current() {
            Some(clip) => Some(clip.intersect(&region)),
            None => Some(region),
        };
        self.batch.ops.push(Op::Chain {
            region,
            content: transform_region(t, &m.rect),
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
            self.device,
            self.queue,
            tx,
            1.0,
            t.shadow.map(AsRef::as_ref),
        );
    }
}
