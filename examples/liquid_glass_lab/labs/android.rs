// Responsibility: The AndroidLiquidGlass lens as an inline composite stage.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/android/lens.wgsl");

/// `vibrancy()`: `colorControlsColorFilter(saturation = 1.5)`.
const VIBRANCY: f32 = 1.5;
/// `HighlightStyle.Default`'s falloff, light angle and white-at-0.5 colour.
const FALLOFF: f32 = 1.0;
const LIGHT_ANGLE_DEGREES: f32 = -45.0;
const RIM_ALPHA: f32 = 0.5;
/// `Highlight.width`: the visible band's inner extent, since the original strokes at
/// twice this and clips the outer half.
const RIM_WIDTH: f32 = 0.5;
/// The package's own catalog scales both lens parameters off the element's **full** short
/// side: `refractionHeight = frac * minDimension * 0.5`, `refractionAmount = frac *
/// minDimension`, at `frac = 0.2` (`GlassPlaygroundContent.kt`). `minDimension` is
/// `2 * halfMin`, so the band collapses to `frac * halfMin` and the amount to `2 * frac *
/// halfMin` -- both are written that way below, from `geo.half_min()`, which is what keeps
/// them consistent with the rest of the demo's logical-pixel contract. Reading the band as
/// `frac * 0.5 * halfMin` halved it (10 px instead of 20 on a 200 px card), which put the
/// whole lens inside a band narrower than its own displacement.
const BAND_FRACTION: f32 = 0.2;
/// `2 * frac` for the amount, negated: `Lens.kt` flips the sign before the shader sees it.
const AMOUNT_FRACTION: f32 = 0.4;
/// `blurRadiusDp`, the RenderEffect blur the AGSL chain runs before the lens. It is a
/// real host pass there, so it is an engine backdrop pre-pass here, not a shader loop.
/// The package's slider starts at 0, so the default is a sharp backdrop.
const BLUR_SIGMA: f32 = 0.0;
/// `chromaticAberration`: the catalog's own slider starts at 0 too, and the shader's
/// dispersion is seven *discrete* taps -- an approximation of a continuous spectrum, so
/// at the corner factor `(x*y)/(halfX*halfY)` the taps land far enough apart to read as
/// stacked copies of the bent edge rather than as fringing. Off is both the package
/// default and the honest default; raise it to see the seven-tap version.
const DISPERSION: f32 = 0.0;

#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_android, order = 600, ctor = new, args = ())]
pub struct LabAndroid;

impl LabAndroid {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LabAndroid {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplyGroupProp for LabAndroid {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self),
            None => Chain::from(self),
        });
    }
}

impl Pass for LabAndroid {
    fn body(&self) -> &'static str {
        WGSL
    }

    /// The body carries the sRGB transfer pair, because upstream is a Skia effect chain and Skia
    /// grades encoded values: `ad_backdrop` encodes around `ad_vibrancy` and decodes back, so the
    /// saturation matrix runs where it was fitted. `space()` stays `Linear` — the pair is in the
    /// body, and a `Gamma` group would wrap an already-adapted pass.
    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::EncodedBody]
    }

    fn param_lanes(&self) -> usize {
        16
    }

    fn params(&self, geo: &Geo, target: &mut [f32]) {
        let half_size = half_extents(geo);
        let short = geo.half_min();
        let lanes = [
            [
                half_size[0],
                half_size[1],
                BAND_FRACTION * short,
                -(AMOUNT_FRACTION * short),
            ],
            [
                geo.corners[0],
                geo.corners[1],
                geo.corners[2],
                geo.corners[3],
            ],
            // depth effect on, dispersion, the blur sigma, Android's vibrancy.
            [1.0, DISPERSION, BLUR_SIGMA, VIBRANCY],
            [
                LIGHT_ANGLE_DEGREES.to_radians(),
                FALLOFF,
                RIM_ALPHA,
                RIM_WIDTH,
            ],
        ];
        write_lanes(target, &lanes);
    }

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        BLUR_SIGMA
    }

    /// The lens compresses the backdrop by up to two pixels per pixel, so its taps carry
    /// explicit gradients and the sampler resolves that minification from the pyramid.
    /// Without one, `textureSampleGrad` clamps to level 0 and the bent contour aliases.
    fn reach(&self, geo: &Geo) -> Reach {
        // The dispersion taps reach the lobe's peak, plus a margin for the shape edge.
        Reach::sampling(Outsets::all(AMOUNT_FRACTION * geo.half_min() + 8.0))
    }
}
