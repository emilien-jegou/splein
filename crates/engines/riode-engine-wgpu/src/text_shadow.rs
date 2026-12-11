// Responsibility: The text-shadow blur stage's emission — the Batch-side half
// that renders the run's soft shadow layers offscreen and composites them
// under the sharp run (plan §15.2; per-glyph blur is forbidden by design).

pub(crate) mod cache;
mod geometry;
mod gpu;

use std::sync::Arc;

use crate::command::{Batch, Op, RunSegment};
use crate::counts;
use crate::texel::{self, Rounding};
use crate::glyph::atlas::GlyphAtlas;
use crate::image::ImageGpu;
use crate::pipeline::ImageVertex;
use riode_core::foundation::{Color, ResolvedRect};
use riode_core::scene::glyph_shadow::GlyphShadowLayer;
pub(crate) use geometry::{ShadowStage, cache_key, run_identity, stage_of};
pub(crate) use gpu::ShadowPipelines;
pub(crate) use gpu::render::{adopt_rendered, RenderedTexture};

/// Offscreen target side cap, device px; a run whose padded ink box exceeds it
/// paints without its blur rather than allocating an oversized texture.
const MAX_TARGET_PX: u32 = 4096;

impl Batch {
    /// Emits one soft (sigma or spread) shadow layer: a cached blurred
    /// silhouette of the sharp run's coverage, composited under it. The
    /// composite op is appended at the stream's end; the caller rotates it
    /// before the sharp glyphs. It is scissored by the same clip stack as
    /// the run. No-op (nothing allocated, nothing painted) when the padded
    /// ink box misses the viewport or exceeds [`MAX_TARGET_PX`].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_soft_shadow_layer(
        &mut self,
        run_id: u64,
        sharp: (u32, u32),
        segments: &[RunSegment],
        layer: &GlyphShadowLayer,
        shadow_color: &Color,
        atlas: &GlyphAtlas,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        op: f32,
    ) {
        let scale = self.scale;
        let frame = self.frame;
        let ink = geometry::verts_ink_bounds(
            &self.glyph_verts[sharp.0 as usize..(sharp.0 + sharp.1) as usize],
        );
        let Some(target) = geometry::target_rect(ink, layer, scale, &self.viewport) else {
            return;
        };
        let (w, h) = (
        texel::offset(target.width, Rounding::Nearest),
        texel::offset(target.height, Rounding::Nearest),
    );
        if w == 0 || h == 0 || w > MAX_TARGET_PX || h > MAX_TARGET_PX {
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| {
                tracing::warn!(
                    width = w,
                    height = h,
                    "text_shadow: padded blur target too large; layer paints without its blur"
                );
            });
            return;
        }
        let key = cache_key(run_id, shadow_color, layer, scale);
        let gpu = match self.text_shadow.hit(key, frame) {
            Some(gpu) => gpu,
            None => {
                let verts =
                    &self.glyph_verts[sharp.0 as usize..(sharp.0 + sharp.1) as usize];
                let pipes = self
                    .text_shadow
                    .pipes
                    .get_or_insert_with(|| ShadowPipelines::new(device));
                let Some(tex) = pipes.render(
                    device, queue, verts, segments, atlas, target, (w, h), layer, scale,
                    shadow_color,
                ) else {
                    return;
                };
                let meter = Arc::clone(self.text_shadow.meter());
                let allocation = self.text_shadow.alloc_key();
                let image = adopt_rendered(
                    &meter,
                    device,
                    RenderedTexture {
                        texture: tex,
                        w,
                        h,
                        key: allocation,
                    },
                );
                self.text_shadow.insert(key, image.clone(), frame);
                image
            }
        };
        self.splice_blur_op(gpu, &target, layer, op);
    }

    /// Pushes the composite quad and its op. The caller rotates the op
    /// before the sharp run's, so this appends at the stream's end.
    ///
    /// The texture holds the silhouette blurred *in place*; the layer's
    /// offset applies at composite time (blur and translation commute), so
    /// one quad carries dx/dy. The texture is already premultiplied linear
    /// RGBA8 with rgb = tint·coverage, so the image pipeline's tint alpha is
    /// the only remaining multiplier (the run's paint opacity; the shadow
    /// colour's own alpha is baked into the texture's tint).
    fn splice_blur_op(
        &mut self,
        gpu: Arc<ImageGpu>,
        target: &ResolvedRect,
        layer: &GlyphShadowLayer,
        op: f32,
    ) {
        let (ox, oy) = (layer.dx * self.scale, layer.dy * self.scale);
        let corners = [
            (target.x, target.y),
            (target.x + target.width, target.y),
            (target.x, target.y + target.height),
            (target.x + target.width, target.y),
            (target.x + target.width, target.y + target.height),
            (target.x, target.y + target.height),
        ];
        let uvs = [
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        let start = counts::fitted(self.image_verts.len());
        for ((px, py), uv) in corners.into_iter().zip(uvs) {
            self.image_verts.push(ImageVertex {
                pos: [px + ox, py + oy],
                uv,
                color: [1.0, 1.0, 1.0, op],
                // A shadow is a blurred run, not replaced content: nothing cuts it.
                local: [0.0, 0.0],
                cut: [0.0; 4],
                extent: [0.0; 4],
            });
        }
        let bind = counts::fitted(self.image_binds.len());
        self.image_binds.push(gpu);
        self.ops.push(Op::Images {
            start,
            count: 6,
            scissor: self.clip.current(),
            bind,
        });
    }
}
