use super::imports::*;

use super::{Batch, LayerStackEntry, Op};

impl Batch {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_chunk(
        &mut self,
        base: &Transform,
        revision: u64,
        layer_id: Option<riode::scene::command::LayerId>,
        commands: &[SceneCommand],
        resources: ChunkResources<'_>,
    ) {
        self.chunk_revision = revision;
        self.chunk_layer_id = layer_id;
        let mut sink = WgpuSink {
            batch: self,
            raster: resources.raster,
            atlas: resources.atlas,
            queue: resources.queue,
            device: resources.device,
            images: resources.images,
        };
        riode::scene::lower_chunk(commands, base, &mut sink);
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
        let region = underlay_region(t, &layer.rect, layer.paint);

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

        let clear_start = self.batch.rect_verts.len() as u32;
        self.batch.emit_base_rect_dev(&region, Color::TRANSPARENT);
        let clear_count = self.batch.rect_verts.len() as u32 - clear_start;
        let cacheable = self.batch.chunk_layer_id == Some(layer.id)
            && self.batch.chunk_revision != 0
            && !layer.paint.reads_backdrop()
            // Only plain composites sample exactly the layer region. An
            // effect quad covers the whole viewport and would read stale
            // texels outside the cleared region of a surface-sized target.
            && layer.paint.composite.is_none();
        self.batch.ops.push(Op::BeginLayer {
            id: layer.id,
            region,
            surface_region,
            paint: layer.paint.clone(),
            fresh: self.batch.current_chunk_fresh,
            clear_start,
            clear_count,
            revision: self.batch.chunk_revision,
            cacheable,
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

        let output = crate::layer_geometry::composite_output_bounds(
            &entry.paint,
            &region,
            &self.batch.viewport,
        );
        let (x0, y0) = (output.x, output.y);
        let (x1, y1) = (output.x + output.width, output.y + output.height);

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
        let underlay_region = underlay_region(t, &m.rect, m.paint);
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

    fn after_children(&mut self, m: &PlacedMaterial) {
        let t = self.batch.device_tx(&m.transform);
        let region = transform_region(t, &m.rect);
        if region.width <= 0.0 || region.height <= 0.0 {
            return;
        }
        let scissor = match self.batch.clip.current() {
            Some(clip) => Some(clip.intersect(&region)),
            None => Some(region),
        };
        self.batch.ops.push(Op::AfterChildren {
            region,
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
