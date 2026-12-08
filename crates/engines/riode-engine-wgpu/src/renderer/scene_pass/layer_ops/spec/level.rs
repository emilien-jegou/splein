// Responsibility: The one map from a declared radius to a capture level, and how deep a chain runs.

use super::super::super::imports::{texel, BackdropRead, Geo, LayerPaint, ResolvedRect, Rounding};
use super::super::super::ScenePassExecutor;

impl ScenePassExecutor<'_> {
    /// The level a `sigma_texels`-radius read lands on: [`blur_lod`](riode_primitives) on the host.
    ///
    /// Level `k` represents `CAPTURE_SIGMA * 2^(k-1)` capture texels, so a pass that asks for
    /// `sigma` reads level `1 + log2(sigma / CAPTURE_SIGMA)`, and a radius below one doubling
    /// reads the sharp level 0. One derivation, three consumers: the chain is *sized* by the
    /// ceiling of this ([`Self::backdrop_mips`]), and the plan records it as the level a read
    /// names — which is what makes a level nobody samples visible instead of implied.
    pub(crate) fn capture_level(sigma_texels: f32) -> f32 {
        if sigma_texels <= riode_render_contract::CAPTURE_SIGMA {
            return 0.0;
        }
        1.0 + (sigma_texels / riode_render_contract::CAPTURE_SIGMA).log2()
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
        phase: riode_render_contract::GroupPhase,
        content: &ResolvedRect,
        scale: f32,
        ratio: f32,
    ) -> Option<BackdropRead> {
        let dpr = scale.max(f32::EPSILON);
        let geo = Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0);
        let geo = paint.resolve_shape_geo(geo);
        let mask = paint.mask.as_ref().map_or(0.0, |mask| mask.backdrop_sigma(&geo));
        let sigma = match phase {
            riode_render_contract::GroupPhase::Surface => [&paint.underlay, &paint.surface],
            riode_render_contract::GroupPhase::Overlay => [&paint.after_children, &None],
            riode_render_contract::GroupPhase::Composite => [&paint.composite, &None],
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
        texel::offset(Self::capture_level(sigma_texels), Rounding::Ceil)
            .min(crate::renderer::layers::max_mips(sw, sh))
    }

}
