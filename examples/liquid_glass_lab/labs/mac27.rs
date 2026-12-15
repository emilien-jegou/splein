// Responsibility: The React Native macOS 27 shader as an inline composite stage.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/react-native-27/glass.wgsl");

/// The 26 port's `defaultParams()` for the shared fields, plus the repo's own `macos27`
/// preset for the three subsystems 27 added.
const SUPERELLIPSE: f32 = 6.5;
const SCALE_REF: f32 = 75.0;
const INNER_AMOUNT: f32 = 4.0;
const INNER_HEIGHT: f32 = 1.0 / 18.0;
const OUTER_AMOUNT: f32 = -13.0;
const OUTER_HEIGHT: f32 = 1.0 / 10.0;
const REFRACT_OPACITY: f32 = 0.65;
const THRESHOLD: [f32; 2] = [-30.0, 0.0];
/// `preset('clear')`'s `blurRadius`, 10 rather than the default 28: the default frost
/// erases the backdrop at these card sizes, which is what made the panel look like a slab.
const BLUR_RADIUS: f32 = 10.0;
const BLUR_DIST: [f32; 4] = [0.0, 8.0, 20.0, 40.0];
const BLUR_ALPHA: [f32; 4] = [1.0, 0.6, 0.3, 0.0];
const ABERRATION_AMOUNT: f32 = 3.0;
const EDGE_BLEED: [f32; 4] = [24.0, 1.0 / 12.0, 32.0, 0.3];
const EDGE_BLEED_DIST: [f32; 2] = [0.0, 14.0];
const BLEED_DARKEN: [f32; 2] = [0.92, 0.0];
const SHADOW: [f32; 4] = [10.0, 1.0 / 20.0, 0.0, 0.004];
const SHADOW_MISC: [f32; 4] = [26.0, 1.0 / 26.0, 0.0, 0.5];
const SHADOW_FACE: [f32; 4] = [1.0, 6.0, 1.0, 0.0];
/// Ring shadow, key fill and blur fill: the `macos27` preset's opacities.
/// `ringShadowOffset.y`, `ringShadowStrokeWidth`, `ringShadowRadius`, `ringShadowOpacity`.
const RING: [f32; 4] = [0.0, 9.0, 30.0, 0.3];
/// `ringShadowMask`: the preset's 1, which is what lets the ring run at all.
const RING_MASK: f32 = 1.0;
/// `keyFillDir.xy`, `keyFillHeight` px. (`macos27`'s `keyFillAmount` 0.7 is not applied --
/// see `KEY_FILL_TUNING`.)
const KEY_FILL: [f32; 3] = [0.35, -0.94, 70.0];
const KEY_FILL_TUNING: [f32; 4] = [0.55, 0.0, 4.0, 0.0];
const BLUR_FILL: [f32; 4] = [48.0, 0.3, 0.22, 0.15];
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

#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_mac27, order = 600, ctor = new, args = ())]
pub struct LabMac27;

impl LabMac27 {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LabMac27 {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplyGroupProp for LabMac27 {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self),
            None => Chain::from(self),
        });
    }
}

impl Pass for LabMac27 {
    fn body(&self) -> &'static str {
        WGSL
    }

    /// The sRGB pair is the reference's own (`r27_to_srgb` / `r27_to_linear`). No fixed level is
    /// read — every tap goes through `backdrop_blurred(sigma)` — so this port declares no
    /// sub-level tap; the 26 port is the one that reads the top mip for its panel mean.
    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::EncodedBody]
    }

    fn param_lanes(&self) -> usize {
        104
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
            [1.0, 0.0, 0.0, 1.0],
            [INNER_AMOUNT, INNER_HEIGHT, OUTER_AMOUNT, OUTER_HEIGHT],
            [THRESHOLD[0], THRESHOLD[1], REFRACT_OPACITY, BLUR_RADIUS],
            EDGE_BLEED,
            [
                EDGE_BLEED_DIST[0],
                EDGE_BLEED_DIST[1],
                BLEED_DARKEN[0],
                BLEED_DARKEN[1],
            ],
            SHADOW,
            SHADOW_MISC,
            SHADOW_FACE,
            RING,
            [RING_MASK, KEY_FILL[0], KEY_FILL[1], KEY_FILL[2]],
            KEY_FILL_TUNING,
            BLUR_FILL,
            // Aberration direction, then the holding-tone opacity (SDR here).
            [ABERRATION_AMOUNT, 1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            BLUR_ALPHA,
            BLUR_DIST,
            FACE_CM[0],
            FACE_CM[1],
            FACE_CM[2],
            BLEED_CM[0],
            BLEED_CM[1],
            BLEED_CM[2],
            SHADOW_CM[0],
            SHADOW_CM[1],
            SHADOW_CM[2],
        ];
        write_lanes(target, &lanes);
    }

    fn reach(&self, geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(
            BLUR_RADIUS.max(BLUR_FILL[0]) + EDGE_BLEED[2] + geo.half_min() * 0.2 + 8.0,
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
