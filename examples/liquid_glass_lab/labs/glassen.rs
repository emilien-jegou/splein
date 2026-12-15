// Responsibility: The glassen orb shader as an inline composite stage, with the four lens controls
// `createGlass` takes editable from the view.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/glassen/glass.wgsl");

/// `P[0].rgb`: glassen's own tint.
const TINT: [f32; 3] = [1.0, 1.0, 1.0];
/// `P[1].y`, the outer shadow's alpha, at `shadow = 1`.
const SHADOW_ALPHA: f32 = 0.12;
/// `P[1].z`, the outer shadow's gaussian scale, in core canvas px.
const SHADOW_SCALE: f32 = 180.0;
const SHADOW_OFFSET: f32 = 12.5;
/// `P[2].x`, the ring shadow's strength, at `shadow = 1`.
const RING: f32 = 0.12;
const FACE_TINT: f32 = 0.05;
const LUMINANCE_REMOVAL: f32 = 0.08;
/// `P[2].w`, the specular pair's shine, at `highlights = 1`.
const SHINE: f32 = 0.4;
/// `P[3].x`, the diffuse highlight's `amount`, at `highlights = 1`.
const DIFFUSE_AMOUNT: f32 = 0.008;
/// The ring shadow's tail sigma, `gaussianTail(ring / 54)`: two of them is how far the halo
/// reaches past the silhouette.
const RING_SIGMA: f32 = 54.0;
/// `U[2].z`, the smooth-union smoothness.
const MERGE: f32 = 2000.0;
/// `U[2].w` at `t = 0`: the key light sits at `-pi/4`, i.e. up and to the left.
const LIGHT: f32 = -core::f32::consts::FRAC_PI_4;
/// `P[3].z`. The reference selects "a scene already drawn by the host" rather than a flat tint;
/// the lab's capture *is* the host scene, so `underlying` is the base tap.
const HOST_SCENE: f32 = 1.0;

/// The four controls `createGlass` takes, and the ranges it clamps them to.
///
/// The reference's API reference states them as an option table: `refraction` default `190` clamped
/// to `0..=350`, `dispersion` default `4` clamped to `0..=12`, `shadow` default `1` clamped to
/// `0..=2`, `highlights` default `1` clamped to `0..=3`. They are multipliers and lengths, not slots:
/// `dispersion` *is* `P[1].x`, `refraction` *is* `P[0].w`, and the two multipliers scale the shadow
/// pair (`P[1].y`, `P[2].x`) and the specular pair (`P[2].w`, `P[3].x`).
///
/// The clamps are applied here rather than left to the call site: the reference refuses to draw
/// outside them, so a card that stated `refraction=1000` would be showing something the reference
/// cannot, and the lab exists to show what it does.
const REFRACTION: core::ops::RangeInclusive<f32> = 0.0..=350.0;
const DISPERSION: core::ops::RangeInclusive<f32> = 0.0..=12.0;
const SHADOW: core::ops::RangeInclusive<f32> = 0.0..=2.0;
const HIGHLIGHTS: core::ops::RangeInclusive<f32> = 0.0..=3.0;

/// What the demo cards were built at: the settings asked for on the reference's own page, not its
/// defaults. `100 / 12` is refraction and dispersion; the reference's defaults are `190 / 4`.
const DEMO_REFRACTION: f32 = 100.0;
const DEMO_DISPERSION: f32 = 12.0;

/// glassen's four lens controls, edited from the view as one named settings value, in the order the
/// reference's option table lists them, in its units and its ranges.
///
/// ```
/// glassen={GlassenSettings {
///     refraction: 100.0,
///     dispersion: 12.0,
///     shadow: 1.0,
///     highlights: 1.0,
/// }}
/// ```
///
/// The five uniform lanes the shader reads are derived from these, so the only numbers a call site
/// has to know are the four the reference documents. Two things the lanes carry are not controls and
/// stay constants: the tint, and the light's angle.
///
/// The example is the demo's own setting — refraction `100`, dispersion `12` — which is what the
/// cards draw when they name no slots at all.
#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = glassen, order = 700, ctor = new, args = GlassenSettings)]
pub struct GlassenSlots {
    refraction: f32,
    dispersion: f32,
    shadow: f32,
    highlights: f32,
}

/// Named inputs for one glassen effect instance.
#[derive(Clone, Copy, Debug)]
pub struct GlassenSettings {
    /// Refraction amount in the reference shader's units.
    pub refraction: f32,
    /// Dispersion amount in the reference shader's units.
    pub dispersion: f32,
    /// Shadow contribution, clamped to the reference range.
    pub shadow: f32,
    /// Highlight contribution, clamped to the reference range.
    pub highlights: f32,
}

impl GlassenSlots {
    /// Each named control is clamped to the reference's range.
    pub fn new(settings: GlassenSettings) -> Self {
        Self {
            refraction: clamp(settings.refraction, REFRACTION),
            dispersion: clamp(settings.dispersion, DISPERSION),
            shadow: clamp(settings.shadow, SHADOW),
            highlights: clamp(settings.highlights, HIGHLIGHTS),
        }
    }

    /// What the demo cards draw: the reference's own page, set to `100 / 12`.
    fn demo() -> Self {
        Self::new(GlassenSettings {
            refraction: DEMO_REFRACTION,
            dispersion: DEMO_DISPERSION,
            shadow: 1.0,
            highlights: 1.0,
        })
    }

    /// The five lanes, in the order `GlassenUniforms` declares them.
    ///
    /// **Five lanes, not eleven slots.** The reference uploads seven geometry `vec4`s and four
    /// appearance `vec4`s; six of the geometry slots describe the smooth union's other three circles
    /// and the orb's elastic pose, and this port has neither (the element is a box, so the field is
    /// one inscribed circle and the pose is identity). Those six are not inputs anything reads here.
    ///
    /// Lane 0's first value is the inscribed circle's radius in core px, which the geometry fills in;
    /// the shader's lengths are calibrated to the reference orb's own radius of `300`, so a card this
    /// size draws those lengths at about three times their size relative to the shape.
    fn lanes(&self, geo: &Geo) -> [[f32; 4]; 5] {
        let half_size = half_extents(geo);
        let radius = half_size[0].min(half_size[1]);
        [
            [radius, MERGE, LIGHT, 0.0],
            [TINT[0], TINT[1], TINT[2], self.refraction],
            [
                self.dispersion,
                SHADOW_ALPHA * self.shadow,
                SHADOW_SCALE,
                SHADOW_OFFSET,
            ],
            [
                RING * self.shadow,
                FACE_TINT,
                LUMINANCE_REMOVAL,
                SHINE * self.highlights,
            ],
            [DIFFUSE_AMOUNT * self.highlights, 0.0, HOST_SCENE, 0.0],
        ]
    }

    fn paint(&self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(*self),
            None => Chain::from(*self),
        });
    }
}

impl Default for GlassenSlots {
    fn default() -> Self {
        Self::demo()
    }
}

impl ApplyGroupProp for GlassenSlots {
    fn apply_group(self, paint: &mut LayerPaint) {
        self.paint(paint);
    }
}

impl Pass for GlassenSlots {
    fn body(&self) -> &'static str {
        WGSL
    }

    /// The reference works in premultiplied display-encoded RGBA throughout: it mixes `P[0].rgb`
    /// into transparent texels, compares coverage against the encoded backdrop, and subtracts
    /// `underlying * (1 - alpha)` before it hands the result over. The body therefore does its own
    /// encode on read (`glassen_tap`) and decode on write, rather than declaring `Space::Gamma` and
    /// wrapping the whole group — the same boundary the kit port records.
    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::EncodedBody]
    }

    fn param_lanes(&self) -> usize {
        20
    }

    fn params(&self, geo: &Geo, target: &mut [f32]) {
        write_lanes(target, &self.lanes(geo));
    }

    /// The orb reads the parent capture and nothing else: no pyramid, no sharp-plus-blurred pair.
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    /// The reference samples its scene at exactly the position it asks for — the refraction *is*
    /// the blur. There is no Gaussian anywhere in it.
    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        0.0
    }

    fn reach(&self, geo: &Geo) -> Reach {
        // Every length in the lanes is a core canvas unit, which is logical px by construction, so
        // the sampling reach is the refraction's own peak plus the dispersion's spread:
        // `refraction * profile(…)` never exceeds `P[0].w`, and the spectrum's fan never exceeds
        // `P[1].x`. The 8 is the capture margin every stage in this lab asks for. Both are read from
        // the lanes, so a clamp or a multiplier that changes them moves the capture with them.
        //
        // And it *paints* outward too, which no other lens port in this lab does: the ring shadow is
        // `gaussianTail((ring - …) / 54)` of a field evaluated 200 px above the edge, so its two
        // tails reach about two 54 px sigmas past the silhouette, and the light bounce in
        // `highlight(…)` darkens the rim it lands on. Declaring only the sampling inset is what
        // makes a painter clip its own halo.
        let lanes = self.lanes(geo);
        let sampling = lanes[1][3].abs() + lanes[2][0].abs() + 8.0;
        Reach::sampling(Outsets::all(sampling))
            .union(Reach::painting(Outsets::all(2.0 * RING_SIGMA)))
    }
}

/// Clamps into the reference's own range, saturating rather than asserting: a card that states a
/// value the reference would refuse gets the value the reference would draw.
fn clamp(value: f32, range: core::ops::RangeInclusive<f32>) -> f32 {
    if value.is_finite() {
        value.clamp(*range.start(), *range.end())
    } else {
        *range.start()
    }
}

/// The card with no controls named: the demo's setting, through the same body as `glassen=(…)`.
///
/// Ordered one *before* `glassen`, which is only observable if someone writes both on one node: the
/// prop that names its controls then wins, and no two props share an `ORDER` (a tie is visible as
/// such in the inspector, and this pair is never meant to tie).
#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_glassen, order = 690, ctor = new, args = ())]
pub struct LabGlassen;

impl LabGlassen {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LabGlassen {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplyGroupProp for LabGlassen {
    fn apply_group(self, paint: &mut LayerPaint) {
        GlassenSlots::demo().paint(paint);
    }
}

impl Pass for LabGlassen {
    fn body(&self) -> &'static str {
        WGSL
    }

    fn approximations(&self) -> &'static [Approximation] {
        GlassenSlots::demo().approximations()
    }

    fn param_lanes(&self) -> usize {
        GlassenSlots::demo().param_lanes()
    }

    fn params(&self, geo: &Geo, target: &mut [f32]) {
        GlassenSlots::demo().params(geo, target);
    }

    fn needs(&self) -> Needs {
        GlassenSlots::demo().needs()
    }

    fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        GlassenSlots::demo().backdrop_sigma(geo)
    }

    fn reach(&self, geo: &Geo) -> Reach {
        GlassenSlots::demo().reach(geo)
    }
}
