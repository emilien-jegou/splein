// Responsibility: The React Native macOS 26 shader as an inline composite stage.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/react-native-26/glass.wgsl");

/// The port's own `defaultParams()`, which is what its GLSL was fitted with. Pixel values
/// were fitted on a 240x150 panel, hence `scale_ref: 75`.
const SUPERELLIPSE: f32 = 6.5;
const SCALE_REF: f32 = 75.0;
const INNER_AMOUNT: f32 = 4.0;
const INNER_HEIGHT: f32 = 1.0 / 18.0;
const OUTER_AMOUNT: f32 = -13.0;
const OUTER_HEIGHT: f32 = 1.0 / 10.0;
const REFRACT_OPACITY: f32 = 0.65;
const THRESHOLD: [f32; 2] = [-30.0, 0.0];
const ABERRATION_AMOUNT: f32 = 3.0;
const ABERRATION_HEIGHT: f32 = 1.0 / 14.0;
/// `preset('clear')`'s `blurRadius`, 10 rather than the default 28: the default frost
/// erases the backdrop at these card sizes, which is what made the panel look like a slab.
const BLUR_RADIUS: f32 = 10.0;
const BLUR_DIST: [f32; 4] = [0.0, 8.0, 20.0, 40.0];
const BLUR_ALPHA: [f32; 4] = [1.0, 0.6, 0.3, 0.0];
const EDGE_BLEED: [f32; 4] = [24.0, 1.0 / 12.0, 32.0, 0.3];
const EDGE_BLEED_DIST: [f32; 2] = [0.0, 14.0];
const BLEED_DARKEN: [f32; 2] = [0.92, 0.0];
const EDGE_RANGE: [f32; 2] = [0.0, 8.0];
const HIGHLIGHT_THRESHOLD: f32 = 0.35;
const HIGHLIGHT_HEIGHT: f32 = 10.0;
const HIGHLIGHT_SOFTNESS: f32 = 0.5;
/// The recipe's own `lightDir`, which is straight down in the shader's Y-up frame.
const LIGHT_DIR: [f32; 2] = [0.0, -1.0];
/// The recipe ships `highlightIntensity: 0`: the specular rim is a term, not a look.
const HIGHLIGHT_INTENSITY: f32 = 0.0;
const SHADOW: [f32; 4] = [10.0, 1.0 / 20.0, 0.0, 0.004];
const SHADOW_MISC: [f32; 4] = [0.0, 1.0 / 26.0, 0.0, 0.5];
const SHADOW_DIST_OFFSET: f32 = 6.0;
const GLINT_GAIN: f32 = 0.1;
const GLINT_TAU: f32 = 1.5;
const EDGE_LINE: [f32; 2] = [0.74, 1.0];
const FACE_CM: [[f32; 4]; 3] = [
    // `preset('clear')`: the repo's own near-clear material. `defaultParams()`'s matrix
    // (row sums 0.18, bias 0.128) maps white to 0.307 -- a smoked panel, which over a white
    // page reads as a flat grey slab. Both are the repo's own values; this is the one the
    // demo's light page asks for.
    [0.78, -0.15, -0.02, 0.06],
    [-0.05, 0.62, -0.02, 0.06],
    [-0.04, -0.14, 0.80, 0.06],
];
const BLEED_CM: [[f32; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];
const SHADOW_CM: [[f32; 4]; 3] = [
    [0.2, 0.0, 0.0, 0.0],
    [0.0, 0.2, 0.0, 0.0],
    [0.0, 0.0, 0.2, 0.0],
];
/// Upstream's own note on this uniform: "the glass recipe ships no luminanceAmount, so
/// uAdaptiveAmount is 0 for platformContentGlass and this is a no-op there: the lift that
/// keeps a dark backdrop legible is already the colour matrix's +0.235 bias, and applying
/// the curve here too double-counts it and washes the panel out to mid-grey." Measured
/// exactly that: white 0.307 became 0.603 under the shipped 0.6.
const ADAPTIVE: f32 = 0.0;
/// `saturation`, `tintAmount` and `reduceTransparency` are the recipe's "unset" sentinels.
const TINT: [f32; 4] = [1.0, 1.0, 1.0, 0.0];

#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_mac26, order = 600, ctor = new, args = ())]
pub struct LabMac26;

impl LabMac26 {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LabMac26 {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplyGroupProp for LabMac26 {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self),
            None => Chain::from(self),
        });
    }
}

impl Pass for LabMac26 {
    fn body(&self) -> &'static str {
        WGSL
    }

    /// The sRGB pair is the reference's own (`rn_to_srgb` / `rn_to_linear`), and
    /// `rn_tap_average` reads the capture's **top mip by name** — a level whose sigma is not the
    /// one any tap asked for, which is what `SubLevelTap` names.
    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::EncodedBody, Approximation::SubLevelTap]
    }

    fn param_lanes(&self) -> usize {
        112
    }

    fn params(&self, geo: &Geo, target: &mut [f32]) {
        let half_size = half_extents(geo);
        let lanes = [
            [
                half_size[0],
                half_size[1],
                if geo.exponent > 0.0 {
                    geo.exponent
                } else {
                    SUPERELLIPSE
                },
                SCALE_REF,
            ],
            [INNER_AMOUNT, INNER_HEIGHT, OUTER_AMOUNT, OUTER_HEIGHT],
            [REFRACT_OPACITY, 1.0, THRESHOLD[0], THRESHOLD[1]],
            [1.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, ABERRATION_AMOUNT, ABERRATION_HEIGHT],
            [0.0, 1.0, 0.0, BLUR_RADIUS],
            BLUR_DIST,
            BLUR_ALPHA,
            EDGE_BLEED,
            [
                EDGE_BLEED_DIST[0],
                EDGE_BLEED_DIST[1],
                BLEED_DARKEN[0],
                BLEED_DARKEN[1],
            ],
            [EDGE_RANGE[0], EDGE_RANGE[1], 0.0, 0.0],
            [
                LIGHT_DIR[0],
                LIGHT_DIR[1],
                HIGHLIGHT_THRESHOLD,
                HIGHLIGHT_HEIGHT,
            ],
            [
                HIGHLIGHT_SOFTNESS,
                HIGHLIGHT_INTENSITY,
                GLINT_GAIN,
                GLINT_TAU,
            ],
            SHADOW,
            SHADOW_MISC,
            [SHADOW_DIST_OFFSET, 1.0, 1.0, EDGE_LINE[0]],
            [EDGE_LINE[1], ADAPTIVE, 0.0, 0.0],
            TINT,
            FACE_CM[0],
            FACE_CM[1],
            FACE_CM[2],
            BLEED_CM[0],
            BLEED_CM[1],
            BLEED_CM[2],
            SHADOW_CM[0],
            SHADOW_CM[1],
            SHADOW_CM[2],
            // No HDR clamping: the demo composites SDR.
            [0.0, 1.0, 1.0, 1.0],
        ];
        write_lanes(target, &lanes);
    }

    fn reach(&self, geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(
            BLUR_RADIUS + ABERRATION_AMOUNT + EDGE_BLEED[2] + geo.half_min() * 0.2 + 8.0,
        ))
    }

    /// The frosted body of the panel, pre-blurred by the engine with a real separable
    /// Gaussian instead of read through `textureLod`.
    ///
    /// `textureLod` over a mip chain is how the reference gets its frost, and it is what a
    /// mip chain is: a box filter per level, bilinear between levels. At this radius that
    /// is ~16 px facets, which on a smooth backdrop reads as pixelation rather than as
    /// frost. The sigma is upstream's own `blurRadius * scale` -- `uBlurRadius` times the
    /// element's `min(half) / scaleRef` -- so only the *method* changes, not the radius.
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    /// `uBlurRadius` times the element's `min(half) / scaleRef`: the reference's own sigma,
    /// resolved per frame because it follows the element.
    fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        BLUR_RADIUS * (geo.half_min() / SCALE_REF)
    }
}
