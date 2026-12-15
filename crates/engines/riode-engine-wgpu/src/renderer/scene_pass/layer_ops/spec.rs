// Responsibility: Layer framebuffer geometry and the backdrop reach a paint declares.

use super::super::imports::*;
use super::super::ScenePassExecutor;

/// Capture texels a snapshot is rounded outward to before it is pooled.
///
/// A class, not a size: the pool is keyed on the allocation's extent, so two cards whose rects
/// differ by a few pixels share one slot only if they land on the same class. 64 texels is about
/// the coarsest rounding that stays under a tenth of a card-sized capture, and it turns the dozens
/// of sizes a scrolling scene asks for into a handful — which is what makes the snapshot pool
/// small instead of one texture per card.
pub(crate) const CAPTURE_CLASS: u32 = 64;

impl ScenePassExecutor<'_> {
    /// Framebuffer geometry for a layer target.
    ///
    /// A region-sized target covers the layer's device-space region; its
    /// origin is the region's floored top-left so shader positions subtract to
    /// texel space. Anything with a material/effect pass keeps surface
    /// coordinates, because those shaders sample with absolute positions.
    /// `resolution` is the node's declared texels-per-device-pixel (II.7.4): `1.0` materialises
    /// the region at device resolution, `0.5` at four texels per sixteen. The *device* extent is
    /// what the paint pipeline normalises against and what the composite reconstructs from, so it
    /// is carried alongside the texels rather than derived from them.
    pub(crate) fn layer_target(
        region: &ResolvedRect,
        region_sized: bool,
        sw: u32,
        sh: u32,
        resolution: f32,
    ) -> LayerTarget {
        if !region_sized {
            return LayerTarget::surface(sw, sh);
        }
        let snapped = region.snapped_to_texels();
        let ox = snapped.x.max(0.0);
        let oy = snapped.y.max(0.0);
        let xe = snapped.right().min(sw as f32);
        let ye = snapped.bottom().min(sh as f32);
        let (device_width, device_height) = ((xe - ox).max(1.0), (ye - oy).max(1.0));
        let ratio = if resolution.is_finite() && resolution > 0.0 {
            resolution
        } else {
            1.0
        };
        LayerTarget {
            origin: Point::new(ox, oy),
            width: texel::offset(device_width * ratio, Rounding::Nearest).max(1),
            height: texel::offset(device_height * ratio, Rounding::Nearest).max(1),
            device_width,
            device_height,
        }
    }

    /// The resolution a layer of this paint is actually materialised at (II.7.4).
    ///
    /// A declaration is honoured only where the engine can *reconstruct* it: the plain composite
    /// states its filter (a bilinear tap over the source's own texel grid), so the node renders
    /// small and the composite upsamples. One path still assumes one texel per device pixel, and
    /// a declaration there is *refused with a reason* in the trace rather than silently
    /// misapplied: a composite chain, whose passes sample the content inside their own
    /// coordinate space.
    ///
    /// - a target that is not region-sized, which has nowhere to put a smaller grid: its extent is
    ///   the surface's, and the ratio would be dropped on the floor.
    ///
    /// A backdrop reader and a layer holding another layer used to be refused on their own,
    /// because both rest on a capture being a texel-for-texel copy out of the parent and a copy
    /// cannot resample. Both are honoured now: the capture *is* the parent target, so it sits on
    /// the parent's own grid (`ensure_layer_slot`), the copy is an identity in that grid
    /// (`copy_backdrop`), and `blur_lod` crosses a device-px radius into it. A resolved parent
    /// therefore hands its ratio down rather than making the copy impossible. What still refuses a
    /// nested layer is `region_sized_layers`, which forces a parent holding a backdrop reader back
    /// to a surface-sized target — and the guard below is the honest statement of that, rather
    /// than a second copy of its rules.
    pub(crate) fn layer_resolution(
        paint: &LayerPaint,
        region: &ResolvedRect,
        region_sized: bool,
    ) -> f32 {
        if !paint.declares_resolution() {
            return 1.0;
        }
        let declared = paint.resolution();
        // Past the resampler's ceiling the source holds more texels per axis than the composite's
        // fixed-bound box spans, and the box would average a narrower footprint than the pixel
        // asked about. The declaration is refused rather than silently under-integrated, and the
        // ceiling comes from the taps rather than a literal, so widening the loop widens this.
        let ceiling = Resample::MAX_RATIO;
        if declared > ceiling {
            riode_core::runtime::frame_trace::event(
                "layer.resolution",
                format_args!(
                    "region={region:?} declared={declared} honored=false \
                     reason=supersampling-above-{ceiling}x"
                ),
            );
            return 1.0;
        }
        let refusal = if paint
            .composite
            .as_ref()
            .is_some_and(|chain| !chain.is_empty())
        {
            Some("composite-chain")
        } else if !region_sized {
            Some("surface-sized-target")
        } else {
            None
        };
        if let Some(reason) = refusal {
            riode_core::runtime::frame_trace::event(
                "layer.resolution",
                format_args!("region={region:?} declared={declared} honored=false reason={reason}"),
            );
            return 1.0;
        }
        riode_core::runtime::frame_trace::event(
            "layer.resolution",
            format_args!("region={region:?} declared={declared} honored=true filter=bilinear"),
        );
        declared
    }

    /// The rect the backdrop snapshot must cover: the layer region grown by every phase's own
    /// sampling reach.
    ///
    /// A backdrop-reading effect does not only read inside its own box: a frost kernel taps
    /// outside the silhouette, and a lens that samples outward compresses the surroundings into
    /// its rim band. Those reads must land on written texels, or they pick up whatever the
    /// recycled snapshot texture held, which shows as a black block at the sampled edge.
    ///
    /// The fold is [`LayerPaint::sampling_insets`] — the same question the damage system asks,
    /// answered once. It used to be `paint.composite` alone, which was a phase special case and
    /// a bug for the other four: a `surface`, `after_children` or `underlay` pass that declares
    /// [`Needs::backdrop`](riode_core::foundation::Needs) had no room for its outward taps and read the
    /// snapshot's margin. Reach is not paint, so this grows the capture and never the silhouette.
    ///
    /// The box is then snapped outward to device texels, and that is II.7.1's one rounding rule.
    /// Two consumers read this rect: the copy, which lands on whole texels, and
    /// `ElementGeo.capture_x/y`, which turns an absolute position into a texel. Let them disagree
    /// by a fraction and a panel sliding subpixel resamples: its geometry moves by the fraction
    /// while the snapshot under it stayed put, so the frost and the refraction crawl. Snapped, a
    /// quarter-pixel sweep leaves the origin identical until the leading edge crosses a texel and
    /// then moves by exactly one, and both consumers say the same thing at every position.
    /// Outward, not nearest: the capture exists to cover what its passes read, and rounding in
    /// would clip the margin the taps need.
    pub(crate) fn backdrop_rect(
        paint: &LayerPaint,
        region: &ResolvedRect,
        content: &ResolvedRect,
        scale: f32,
    ) -> ResolvedRect {
        // Nothing samples the parent capture: the layer's own box is the whole truth, and a
        // larger copy would be paid for by a frame that reads none of it.
        if !paint.reads_backdrop() {
            return *region;
        }
        let dpr = scale.max(f32::EPSILON);
        // Unresolved on purpose: `sampling_insets` resolves the shape geometry itself, and doing
        // it twice would apply an authored shape offset twice.
        let geo = Geo::new([content.width / dpr, content.height / dpr], [0.0; 4], 0.0);
        let reach = paint.sampling_insets(&geo).largest() * dpr;
        let box_ = if reach <= 0.0 {
            *region
        } else {
            region.outset(Outsets::all(reach))
        };
        box_.snapped_to_texels()
    }

    /// The widest blur any of this paint's passes asks of the capture, in device px.
    ///
    /// `Chain::backdrop_sigma` is the contract: a pass states the radius it samples at, and the
    /// chain has to reach the level that radius names. Every phase that samples the capture
    /// takes part — `underlay` draws before the layer's children but still samples the capture,
    /// so leaving it out sizes a chain shallower than the level its read names, and the shader
    /// clamps to a blur the pass never asked for. Reach is not blur: a lens that samples
    /// 40 px outward still reads one sharp texel per tap.
    pub(crate) fn backdrop_sigma(paint: &LayerPaint, content: &ResolvedRect, scale: f32) -> f32 {
        let dpr = scale.max(f32::EPSILON);
        let geo = Geo::new([content.width / dpr, content.height / dpr], [0.0; 4], 0.0);
        let geo = paint.resolve_shape_geo(geo);
        [
            paint.underlay.as_ref(),
            paint.surface.as_ref(),
            paint.after_children.as_ref(),
            paint.composite.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|chain| chain.backdrop_sigma(&geo))
        .fold(0.0, f32::max)
        .max(
            paint
                .mask
                .as_ref()
                .map_or(0.0, |mask| mask.backdrop_sigma(&geo)),
        ) * dpr
    }

    /// What this phase's chain reads from a capture, in the level it lands on.
    ///
    /// `None` when the phase samples no capture: a chain that reads nothing keeps nothing, and
    /// that is what makes level liveness a property of the plan rather than of the allocation.
    pub(crate) fn phase_backdrop(
        &self,
        paint: &LayerPaint,
        phase: crate::compose::GroupPhase,
        content: &ResolvedRect,
    ) -> Option<BackdropRead> {
        let ratio = super::super::capture_of(self.layers).map_or(1.0, |capture| capture.rect.ratio);
        Self::phase_lod(paint, phase, content, self.scale, ratio)
    }

    /// The allocation a snapshot of `rect` occupies: `rect` grown outward to a pooled class.
    ///
    /// The capture is a copy of the parent target, so it lives on the parent's *texel grid*: the
    /// class edge is a whole number of texels from the parent's origin, which is what keeps the
    /// copy an identity rather than a resample. Rounded outward so a frame of twelve slightly
    /// different cards asks the pool for one size instead of twelve — the pool is keyed on the
    /// size, and a size nobody else asks for is a texture nobody else can borrow. Clipped to the
    /// parent, so a card at the surface's edge cannot claim texels the parent does not have and a
    /// read past the edge meets the boundary policy rather than whatever the slot held before.
    ///
    /// This is the whole of the region-sized snapshot: the copy fills the allocation, so every
    /// texel inside it is current, and what a layer costs is its own rect plus one class of slack
    /// instead of the parent's whole surface.
    pub(crate) fn capture_target(rect: &ResolvedRect, parent: LayerTarget) -> LayerTarget {
        let q = parent.resolution().max(f32::EPSILON);
        let quantum = CAPTURE_CLASS as f32;
        let span = |near: f32, far: f32, origin: f32, limit: u32| {
            let at = |device: f32| (device - origin) * q;
            let start = (at(near) / quantum).floor() * quantum;
            let end = (at(far) / quantum).ceil() * quantum;
            let start = texel::texel(start, limit, Rounding::Floor);
            let end = texel::texel(end, limit, Rounding::Ceil);
            (start, end.max(start + 1))
        };
        let (x0, x1) = span(rect.x, rect.right(), parent.origin.x, parent.width);
        let (y0, y1) = span(rect.y, rect.bottom(), parent.origin.y, parent.height);
        let (width, height) = ((x1 - x0).max(1), (y1 - y0).max(1));
        LayerTarget {
            origin: Point::new(
                parent.origin.x + x0 as f32 / q,
                parent.origin.y + y0 as f32 / q,
            ),
            width,
            height,
            device_width: width as f32 / q,
            device_height: height as f32 / q,
        }
    }

    /// The depth of the chain this layer's capture needs: the deepest level a phase read names.
    ///
    /// Sized from the per-phase reads — the same `phase_lod` derivation the plan records — so
    /// the chain the executor builds and the reads the plan records cannot disagree: every
    /// level the chain builds is the ceiling of some read, and a read past the top would be a
    /// clamp on a blur the pass never asked for. The sigma-to-level conversion and the
    /// parent-resolution crossing live in `phase_lod`, stated once. The depth is capped by the
    /// allocation's own halving limit, because that is the texture the levels are built in:
    /// asking for a level the allocation has no room for would be a plan promising a texture
    /// the frame does not have.
    pub(crate) fn capture_mips(
        &self,
        paint: &LayerPaint,
        content: &ResolvedRect,
        allocation: LayerTarget,
    ) -> u32 {
        if !Self::layer_needs_backdrop(paint) {
            return 0;
        }
        let ratio = self.capture_parent().resolution();
        let deepest = [
            crate::compose::GroupPhase::Surface,
            crate::compose::GroupPhase::Overlay,
            crate::compose::GroupPhase::Composite,
        ]
        .into_iter()
        .filter_map(|phase| Self::phase_lod(paint, phase, content, self.scale, ratio))
        .fold(0.0_f32, |deepest, read| deepest.max(read.lod));
        texel::offset(deepest, Rounding::Ceil).min(crate::renderer::layers::max_mips(
            allocation.width,
            allocation.height,
        ))
    }

    /// Whether a layer containing this paint must capture its parent.
    ///
    /// Every phase is asked, `after_children` included: an overlay that samples the backdrop
    /// needs the snapshot as much as a composite does, and a shape pass can declare it too.
    pub(super) fn layer_needs_backdrop(paint: &LayerPaint) -> bool {
        paint.reads_backdrop()
    }

    /// The content target and the capture a layer of this paint renders through.
    ///
    /// Content slots and backdrop snapshots live in separate pools. They used to share one
    /// (`depth` / `depth+1`), so a nested layer's content overwrote its parent's backdrop; they
    /// are also chosen by size rather than by nesting depth, so twelve differently sized cards
    /// at depth 0 keep twelve sized targets instead of reallocating one.
    pub(super) fn ensure_layer_slot(
        &mut self,
        needs_backdrop: bool,
        target: LayerTarget,
        capture: LayerTarget,
        mips: u32,
    ) -> (usize, Option<usize>) {
        let (sw, sh) = (target.width, target.height);
        let started = encode_census::timer();
        let slot = self.layers.acquire_slot(FilterSlotSpec {
            device: &self.gpu.device,
            filter_layout: &self.pipes.filter_layout,
            slot: self.layers.stack.len(),
            sw,
            sh,
            origin: target.origin,
            device_extent: (target.device_width, target.device_height),
            src_origin_buf: &self.buffers.src_origin_buf,
            mips: 0,
            mip: None,
        });
        encode_census::record(started, encode_census::targets_sink);
        let backdrop = needs_backdrop.then(|| {
            // A capture is a *copy of the parent target*, so it is materialised on the parent's
            // own grid: same resolution, an origin on its texel lattice, and a rect `capture_target`
            // rounded outward. That is what makes the copy an identity in texel space, and it is
            // why a parent that declared a resolution hands its ratio down to what the child samples.
            self.layers.acquire_backdrop(FilterSlotSpec {
                device: &self.gpu.device,
                filter_layout: &self.pipes.filter_layout,
                slot: self.layers.stack.len(),
                sw: capture.width,
                sh: capture.height,
                origin: capture.origin,
                device_extent: (capture.device_width, capture.device_height),
                src_origin_buf: &self.buffers.src_origin_buf,
                mips,
                mip: Some(MipBindings {
                    layout: &self.pipes.glyph_layout,
                    sampler: &self.pipes.glyph_sampler_linear,
                }),
            })
        });
        (slot, backdrop)
    }
}

#[cfg(test)]
#[path = "spec/capture_tests.rs"]
mod capture_tests;
#[path = "spec/level.rs"]
mod level;
#[cfg(test)]
#[path = "spec/lod_tests.rs"]
mod lod_tests;
#[cfg(test)]
#[path = "spec/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "spec/translation.rs"]
mod translation;
