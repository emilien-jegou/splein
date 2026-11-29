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
            width: ((device_width * ratio).round() as u32).max(1),
            height: ((device_height * ratio).round() as u32).max(1),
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
            riode::runtime::frame_trace::event(
                "layer.resolution",
                format_args!(
                    "region={region:?} declared={declared} honored=false \
                     reason=supersampling-above-{ceiling}x"
                ),
            );
            return 1.0;
        }
        let refusal = if paint.composite.as_ref().is_some_and(|chain| !chain.is_empty()) {
            Some("composite-chain")
        } else if !region_sized {
            Some("surface-sized-target")
        } else {
            None
        };
        if let Some(reason) = refusal {
            riode::runtime::frame_trace::event(
                "layer.resolution",
                format_args!(
                    "region={region:?} declared={declared} honored=false reason={reason}"
                ),
            );
            return 1.0;
        }
        riode::runtime::frame_trace::event(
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
    /// [`Needs::backdrop`](riode::foundation::Needs) had no room for its outward taps and read the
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
        let geo = Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0);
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
    /// `Chain::backdrop_sigma` is the contract, and it is the only thing that decides how
    /// deep the chain has to be: a pass states the radius it samples at. Reach is not blur —
    /// a lens that *samples* 40 px outward still reads one sharp texel per tap.
    pub(crate) fn backdrop_sigma(paint: &LayerPaint, content: &ResolvedRect, scale: f32) -> f32 {
        let dpr = scale.max(f32::EPSILON);
        let geo = Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0);
        let geo = paint.resolve_shape_geo(geo);
        [
            paint.surface.as_ref(),
            paint.after_children.as_ref(),
            paint.composite.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|chain| chain.backdrop_sigma(&geo))
        .fold(0.0, f32::max)
        .max(paint.mask.as_ref().map_or(0.0, |mask| mask.backdrop_sigma(&geo)))
            * dpr
    }

    /// The level a `sigma_texels`-radius read lands on: [`blur_lod`](riode_primitives) on the host.
    ///
    /// Level `k` represents `CAPTURE_SIGMA * 2^(k-1)` capture texels, so a pass that asks for
    /// `sigma` reads level `1 + log2(sigma / CAPTURE_SIGMA)`, and a radius below one doubling
    /// reads the sharp level 0. One derivation, three consumers: the chain is *sized* by the
    /// ceiling of this ([`Self::backdrop_mips`]), and the plan records it as the level a read
    /// names — which is what makes a level nobody samples visible instead of implied.
    pub(crate) fn capture_level(sigma_texels: f32) -> f32 {
        if sigma_texels <= riode_primitives::CAPTURE_SIGMA {
            return 0.0;
        }
        1.0 + (sigma_texels / riode_primitives::CAPTURE_SIGMA).log2()
    }

    /// The level one phase's passes sample the capture at, when they sample it at all.
    ///
    /// `ratio` is the capture's texels per device pixel — the parent's own resolution, the same
    /// number `geo.capture_ratio` carries into the shader — because a pass states its radius in
    /// device px while the chain doubles in capture texels.
    ///
    /// The shadow phase draws the underlay and the surface in one chain, so the two are folded: a
    /// chain is as deep as its widest reader, and recording the wider of the two errs towards
    /// keeping a level rather than calling a live one dead.
    pub(crate) fn phase_lod(
        paint: &LayerPaint,
        phase: riode_primitives::GroupPhase,
        content: &ResolvedRect,
        scale: f32,
        ratio: f32,
    ) -> Option<BackdropRead> {
        let dpr = scale.max(f32::EPSILON);
        let geo = Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0);
        let geo = paint.resolve_shape_geo(geo);
        let mask = paint.mask.as_ref().map_or(0.0, |mask| mask.backdrop_sigma(&geo));
        let sigma = match phase {
            riode_primitives::GroupPhase::Surface => [&paint.underlay, &paint.surface],
            riode_primitives::GroupPhase::Overlay => [&paint.after_children, &None],
            riode_primitives::GroupPhase::Composite => [&paint.composite, &None],
        }
        .into_iter()
        .flatten()
        .map(|chain| chain.backdrop_sigma(&geo))
        .fold(mask, f32::max)
            * dpr;
        (sigma > 0.0).then(|| BackdropRead {
            lod: Self::capture_level(sigma * ratio),
        })
    }

    /// Chain depth a `sw x sh` device-px capture needs in order to serve `sigma_px`.
    ///
    /// Level `k` represents `CAPTURE_SIGMA * 2^(k-1)` capture texels, so `blur_lod(sigma)` lands
    /// on level `1 + log2(sigma_texels / CAPTURE_SIGMA)` and the chain has to reach its ceiling.
    /// `sigma_texels` is the radius in the capture's own grid, not in device px — see
    /// [`Self::capture_mips`] for the conversion, which is the wrong way round with no ratio. It
    /// is
    /// capped by the capture's own halving limit rather than by the layer region's — the
    /// snapshot keeps surface dimensions while the content target may be region-sized, so
    /// sizing the chain off the region stopped it short of the radii the surface could carry
    /// (and short of its deepest level, which is what a caller wanting the capture's mean
    /// reads; a 484 px-wide card on a 1024 px surface got 9 levels for a 4-level-deep
    /// texture).
    pub(crate) fn backdrop_mips(sw: u32, sh: u32, sigma_texels: f32) -> u32 {
        (Self::capture_level(sigma_texels).ceil().max(0.0) as u32)
            .min(crate::renderer::layers::max_mips(sw, sh))
    }

    /// What this phase's chain reads from a capture, in the level it lands on.
    ///
    /// `None` when the phase samples no capture: a chain that reads nothing keeps nothing, and
    /// that is what makes level liveness a property of the plan rather than of the allocation.
    pub(crate) fn phase_backdrop(
        &self,
        paint: &LayerPaint,
        phase: riode_primitives::GroupPhase,
        content: &ResolvedRect,
    ) -> Option<BackdropRead> {
        let ratio = super::super::capture_of(self.layers).map_or(1.0, |capture| capture.rect.ratio);
        Self::phase_lod(paint, phase, content, self.scale, ratio)
    }

    /// Levels the capture of this layer's parent needs for the radii this paint asks for.
    ///
    /// Both arguments are the *capture's*, because that is what the chain is built from: a
    /// capture is the parent target copied, so it carries the parent's texel count and the
    /// parent's resolution. A pass states its radius in device px, and a level of the chain
    /// doubles in capture texels, so the radius crosses over here — the same conversion
    /// `blur_lod` makes in the shader, made once for the allocation it sizes.
    pub(crate) fn capture_mips(&self, paint: &LayerPaint, content: &ResolvedRect) -> u32 {
        if !Self::layer_needs_backdrop(paint) {
            return 0;
        }
        let parent = self.capture_parent();
        Self::backdrop_mips(
            parent.width,
            parent.height,
            Self::backdrop_sigma(paint, content, self.scale) * parent.resolution(),
        )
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
            // own grid: same texel count, same origin, same device extent. That is what makes
            // the copy an identity in texel space, and it is why a parent that declared a
            // resolution hands its ratio down to everything the child samples.
            let capture = self.capture_parent();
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
#[path = "spec/lod_tests.rs"]
mod lod_tests;
#[cfg(test)]
#[path = "spec/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "spec/translation.rs"]
mod translation;
