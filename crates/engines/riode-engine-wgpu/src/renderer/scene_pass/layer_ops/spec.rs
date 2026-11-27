// Responsibility: Layer framebuffer geometry and the backdrop reach a paint declares.

use super::super::imports::*;
use super::super::ScenePassExecutor;

impl ScenePassExecutor<'_> {
    /// Framebuffer geometry for a layer target.
    ///
    /// A region-sized target covers the layer's device-space region; its
    /// origin is the region's floored top-left so shader positions subtract to
    /// texel space. Anything with a material/effect pass keeps surface
    /// coordinates, because those shaders sample with absolute positions.
    pub(crate) fn layer_target(
        region: &ResolvedRect,
        region_sized: bool,
        sw: u32,
        sh: u32,
    ) -> LayerTarget {
        if !region_sized {
            return LayerTarget::surface(sw, sh);
        }
        let ox = region.x.floor().max(0.0);
        let oy = region.y.floor().max(0.0);
        let xe = (region.x + region.width).ceil().min(sw as f32);
        let ye = (region.y + region.height).ceil().min(sh as f32);
        LayerTarget {
            origin: Point::new(ox, oy),
            width: (xe - ox).max(1.0) as u32,
            height: (ye - oy).max(1.0) as u32,
        }
    }

    /// The rect the backdrop snapshot must cover: the layer region grown by the
    /// composite stages' own sampling reach.
    ///
    /// A backdrop-reading effect does not only read inside its own box: a frost
    /// kernel taps outside the silhouette, and a lens that samples outward
    /// compresses the surroundings into its rim band. Those reads must land on
    /// written texels, or they pick up whatever the recycled snapshot texture
    /// held, which shows as a black block at the sampled edge.
    /// `LayerPaint::outsets` deliberately excludes composite stages, so the growth
    /// is declared by the stage itself through `backdrop_outsets`.
    pub(super) fn backdrop_rect(
        paint: &LayerPaint,
        region: &ResolvedRect,
        content: &ResolvedRect,
        scale: f32,
    ) -> ResolvedRect {
        let Some(effect) = paint.composite.as_ref() else {
            return *region;
        };
        let dpr = scale.max(f32::EPSILON);
        let geo = riode::foundation::Geo::new(
            content.width / dpr,
            content.height / dpr,
            [0.0; 4],
            0.0,
        );
        let reach = effect.reach(&paint.resolve_shape_geo(geo)).inset.largest() * dpr;
        if reach <= 0.0 {
            *region
        } else {
            region.outset(Outsets::all(reach))
        }
    }

    /// Chain depth for a backdrop capture: every level, down to a 1x1 mean.
    ///
    /// Level 0 stays the sharp capture and each following level adds `CAPTURE_SIGMA`, so the
    /// pyramid answers *any* sigma a pass asks for through `blur_lod` -- the depth is a
    /// property of the capture, not of one shader's blur radius. It also makes the top level
    /// the capture's mean, which is exactly what `backdropAverageColor` reads; deriving the
    /// depth from the widest declared sigma instead stopped the chain short of the mean and
    /// let a 32x-downsample pass for it.
    pub(super) fn backdrop_mips(target: LayerTarget) -> u32 {
        crate::renderer::layers::max_mips(target.width, target.height)
    }

    /// Whether a layer containing this paint must capture its parent.
    ///
    /// Every phase is asked, `after_children` included: an overlay that samples the backdrop
    /// needs the snapshot as much as a composite does, and a shape pass can declare it too.
    pub(super) fn layer_needs_backdrop(paint: &LayerPaint) -> bool {
        paint.reads_backdrop()
    }

    /// Content slots and backdrop snapshots live in separate pools, each
    /// indexed by depth. They used to share one pool (`depth` / `depth+1`),
    /// so a nested layer's content overwrote its parent's backdrop.
    pub(super) fn ensure_layer_slot(
        &mut self,
        slot: usize,
        needs_backdrop: bool,
        target: LayerTarget,
        mips: u32,
    ) {
        let sw = target.width;
        let sh = target.height;
        self.layers.ensure_slot(FilterSlotSpec {
            device: &self.gpu.device,
            filter_layout: &self.pipes.filter_layout,
            slot,
            sw,
            sh,
            origin: target.origin,
            src_origin_buf: &self.buffers.src_origin_buf,
            mips: 0,
            mip: None,
        });
        if needs_backdrop {
            // The snapshot keeps surface dimensions and origin: backdrop
            // effects sample it in absolute device coordinates, while the
            // content target may be region-sized.
            self.layers.ensure_backdrop(FilterSlotSpec {
                device: &self.gpu.device,
                filter_layout: &self.pipes.filter_layout,
                slot,
                sw: self.sw,
                sh: self.sh,
                origin: Point::new(0.0, 0.0),
                src_origin_buf: &self.buffers.src_origin_buf,
                mips,
                mip: Some(MipBindings {
                    layout: &self.pipes.glyph_layout,
                    sampler: &self.pipes.glyph_sampler_linear,
                }),
            });
        }
    }
}
