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
    /// small and the composite upsamples. Three paths still assume one texel per device pixel and
    /// a declaration there is *refused with a reason* in the trace rather than silently
    /// misapplied:
    ///
    /// - a composite chain, whose passes sample the content inside their own coordinate space;
    /// - a backdrop reader, whose passes sample a surface-sized capture in absolute device px and
    ///   whose snapshot is a copy out of the parent;
    /// - a layer holding another layer, whose own backdrop snapshot is that same copy.
    pub(crate) fn layer_resolution(
        paint: &LayerPaint,
        region: &ResolvedRect,
        contains_layers: bool,
    ) -> f32 {
        if !paint.declares_resolution() {
            return 1.0;
        }
        let declared = paint.resolution();
        let refusal = if !paint.composite.as_ref().is_none_or(|chain| chain.is_empty()) {
            Some("composite-chain")
        } else if paint.reads_backdrop() {
            Some("backdrop-reader")
        } else if contains_layers {
            Some("nested-layer")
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
    pub(crate) fn backdrop_rect(
        paint: &LayerPaint,
        region: &ResolvedRect,
        content: &ResolvedRect,
        scale: f32,
    ) -> ResolvedRect {
        let Some(effect) = paint.composite.as_ref() else {
            return *region;
        };
        let dpr = scale.max(f32::EPSILON);
        let geo = Geo::new(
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
            * dpr
    }

    /// Chain depth a `sw x sh` device-px capture needs in order to serve `sigma_px`.
    ///
    /// Level `k` represents `CAPTURE_SIGMA * 2^(k-1)` device px, so `blur_lod(sigma)` lands on
    /// level `1 + log2(sigma / CAPTURE_SIGMA)` and the chain has to reach its ceiling. It is
    /// capped by the capture's own halving limit rather than by the layer region's — the
    /// snapshot keeps surface dimensions while the content target may be region-sized, so
    /// sizing the chain off the region stopped it short of the radii the surface could carry
    /// (and short of its deepest level, which is what a caller wanting the capture's mean
    /// reads; a 484 px-wide card on a 1024 px surface got 9 levels for a 4-level-deep
    /// texture).
    pub(crate) fn backdrop_mips(sw: u32, sh: u32, sigma_px: f32) -> u32 {
        if sigma_px <= riode_primitives::CAPTURE_SIGMA {
            return 0;
        }
        let levels = 1.0 + (sigma_px / riode_primitives::CAPTURE_SIGMA).log2();
        (levels.ceil().max(0.0) as u32).min(crate::renderer::layers::max_mips(sw, sh))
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
            src_origin_buf: &self.buffers.src_origin_buf,
            mips: 0,
            mip: None,
        });
        encode_census::record(started, encode_census::targets_sink);
        let backdrop = needs_backdrop.then(|| {
            // The snapshot keeps surface dimensions and origin: backdrop effects sample it in
            // absolute device coordinates, while the content target may be region-sized.
            self.layers.acquire_backdrop(FilterSlotSpec {
                device: &self.gpu.device,
                filter_layout: &self.pipes.filter_layout,
                slot: self.layers.stack.len(),
                sw: self.sw,
                sh: self.sh,
                origin: Point::new(0.0, 0.0),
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
mod tests {
    use super::*;

    /// The chain has to reach the radius a pass declares, and stop at the capture's limit.
    ///
    /// It used to be sized by the *layer region* while the snapshot texture kept surface
    /// dimensions, so a small card on a large surface allocated its chain from the card and
    /// `blur_lod` quietly saturated at whatever the card's halving limit was.
    #[test]
    fn the_chain_reaches_the_declared_radius() {
        // Nothing asked for: level 0 only.
        assert_eq!(ScenePassExecutor::backdrop_mips(1024, 760, 0.0), 0);
        assert_eq!(
            ScenePassExecutor::backdrop_mips(1024, 760, riode_primitives::CAPTURE_SIGMA),
            0
        );
        // `frost: 20` at dpr 1 is sigma 7: level 1 + log2(7 / 3.95) = 1.83, so two levels.
        assert_eq!(ScenePassExecutor::backdrop_mips(1024, 760, 7.0), 2);
        // More radius never means fewer levels.
        let mut last = 0;
        for sigma in [2.0f32, 4.0, 7.0, 16.0, 32.0, 64.0, 128.0] {
            let mips = ScenePassExecutor::backdrop_mips(1024, 760, sigma);
            assert!(mips >= last, "sigma {sigma} asked for {mips} levels after {last}");
            last = mips;
        }
        // A small card on a big surface is no longer the constraint.
        assert!(
            ScenePassExecutor::backdrop_mips(1024, 760, 400.0)
                > crate::renderer::layers::max_mips(60, 60),
            "a 60 px region capped the chain of a 1024 px capture"
        );
        // And the capture's own halving limit caps it.
        assert_eq!(
            ScenePassExecutor::backdrop_mips(4, 4, 1e6),
            crate::renderer::layers::max_mips(4, 4)
        );
    }

    /// A declared resolution sizes the target and only reaches the plain composite.
    ///
    /// The decision is a refusal with a reason, not a silent clamp: a composite chain samples its
    /// content from inside its own pass, in that pass's coordinate space, so shrinking the target
    /// under it would change what the chain reads rather than how finely it is stored.
    #[test]
    fn a_resolution_is_honored_only_where_the_composite_can_reconstruct_it() {
        use riode::foundation::Chain;
        use riode_primitives::effects::Opacity;
        let region = ResolvedRect::new(10.0, 20.0, 100.0, 50.0);
        let plain = LayerPaint {
            resolution: 0.5,
            ..LayerPaint::default()
        };
        assert_eq!(
            ScenePassExecutor::layer_resolution(&plain, &region, false),
            0.5,
            "a plain composite states its filter, so the node may declare its own resolution"
        );
        let chained = LayerPaint {
            composite: Some(Chain::from(Opacity::new(0.5))),
            ..plain.clone()
        };
        assert_eq!(
            ScenePassExecutor::layer_resolution(&chained, &region, false),
            1.0,
            "a composite chain still assumes one texel per device pixel"
        );
        // An unspecified resolution is device resolution, however the field was left.
        assert_eq!(
            ScenePassExecutor::layer_resolution(&LayerPaint::default(), &region, false),
            1.0
        );
        // A layer holding another layer cannot be scaled under it either: the child's backdrop
        // snapshot is a copy, and a copy does not resample.
        assert_eq!(
            ScenePassExecutor::layer_resolution(&plain, &region, true),
            1.0
        );
        // A backdrop reader samples a surface-sized capture in absolute device px, and its
        // snapshot is a copy out of the parent.
        let reader = LayerPaint {
            surface: Some(Chain::from(riode_primitives::primitives::Blur::new(8.0))),
            ..plain.clone()
        };
        assert_eq!(
            ScenePassExecutor::layer_resolution(&reader, &region, false),
            1.0
        );

        // The target, not only the decision: half the texels over the same device rect.
        let target = ScenePassExecutor::layer_target(&region, true, 1024, 760, 0.5);
        assert_eq!((target.width, target.height), (50, 25));
        assert_eq!((target.device_width, target.device_height), (100.0, 50.0));
        assert_eq!(target.resolution(), 0.5);
        let native = ScenePassExecutor::layer_target(&region, true, 1024, 760, 1.0);
        assert_eq!((native.width, native.height), (100, 50));
        assert!(!native.is_scaled(), "1:1 must not be a scaled target");
    }

    /// A retained slot must be sized like the target it was copied out of.
    ///
    /// These were rounded by different rules — the target ceils its far edge, the retained slot
    /// truncated its width — so a fractional card was copied from a target one column wider than
    /// the texture it was stored in, and the missing column came and went as the card's fractional
    /// part swept. A one-pixel flicker on a sliding panel, from two roundings of one rect.
    #[test]
    fn a_retained_slot_is_sized_like_the_target_it_copies() {
        for geometry in [
            (214.7, 12.25, 215.8, 146.4),
            (0.0, 0.0, 100.0, 50.0),
            (10.4, 20.4, 0.4, 0.4),
            (827.8, 199.944, 182.8, 168.0),
        ] {
            let region = ResolvedRect::new(geometry.0, geometry.1, geometry.2, geometry.3);
            let target = ScenePassExecutor::layer_target(&region, true, 1024, 760, 1.0);
            assert_eq!(
                retained_extent(&region),
                (target.width, target.height),
                "region {region:?} is stored at a different size than it is rendered into"
            );
        }
    }
}
