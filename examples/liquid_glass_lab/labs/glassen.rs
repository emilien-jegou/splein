// Responsibility: The glassen orb shader as an inline composite stage.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/glassen/glass.wgsl");

/// `appearance()`'s light set, slot for slot (`crates/glass-core/src/orb/appearance.rs`).
/// Every control sits at its default (`shadow = 1`, `highlights = 1`) except the two the lab
/// raises to read the optics: `refraction (bend) = 100`, `dispersion (fringe) = 12`.
const TINT: [f32; 3] = [1.0, 1.0, 1.0];
/// `P[0].w`: how far the lens pulls the scene in, in core canvas px.
const BEND: f32 = 100.0;
/// `P[1].x`: the spectrum's spread, in core canvas px — the seven taps fan out by this much.
const FRINGE: f32 = 12.0;
const SHADOW_ALPHA: f32 = 0.12;
const SHADOW_SCALE: f32 = 180.0;
const SHADOW_OFFSET: f32 = 12.5;
const RING: f32 = 0.12;
const FACE_TINT: f32 = 0.05;
const LUMINANCE_REMOVAL: f32 = 0.08;
const SHINE: f32 = 0.4;
/// `P[3].x`, the diffuse highlight's `amount`.
const DIFFUSE_AMOUNT: f32 = 0.008;
/// The ring shadow's tail sigma, `gaussianTail(ring / 54)`: two of them is how far the halo
/// reaches past the silhouette.
const RING_SIGMA: f32 = 54.0;
/// `U[2].z`, the smooth-union smoothness. The reference keeps it at 2000 because its idle surface
/// breathes into four extra circles; the lab's orb is still, so the union has one term and this
/// only has to be non-zero for a future second circle.
const MERGE: f32 = 2000.0;
/// `U[2].w` at `t = 0`: the key light sits at `-pi/4`, i.e. up and to the left.
const LIGHT: f32 = -core::f32::consts::FRAC_PI_4;
/// `P[3].z`. The reference selects "a scene already drawn by the host" rather than a flat tint;
/// the lab's capture *is* the host scene, so `underlying` is the base tap.
const HOST_SCENE: f32 = 1.0;

#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_glassen, order = 700, ctor = new, args = ())]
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
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self),
            None => Chain::from(self),
        });
    }
}

impl Pass for LabGlassen {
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
        let half_size = half_extents(geo);
        // The orb's own radius is the constant `RADIUS = 300` core px on a fixed 1086 canvas; the
        // lab element has no canvas, so the circle is inscribed in the box instead: the reference
        // shape, at the element's size.
        let radius = half_size[0].min(half_size[1]);
        let lanes = [
            [radius, MERGE, LIGHT, 0.0],
            [TINT[0], TINT[1], TINT[2], BEND],
            [FRINGE, SHADOW_ALPHA, SHADOW_SCALE, SHADOW_OFFSET],
            [RING, FACE_TINT, LUMINANCE_REMOVAL, SHINE],
            [DIFFUSE_AMOUNT, 0.0, HOST_SCENE, 0.0],
        ];
        write_lanes(target, &lanes);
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

    fn reach(&self, _geo: &Geo) -> Reach {
        // Every length above is a core canvas unit, which is logical px by construction, so the
        // sampling reach is the refraction's own peak plus the fringe's: `bend * profile(…)` never
        // exceeds `BEND`, and the dispersion spread never exceeds `FRINGE`. The 8 is the capture
        // margin every stage in this lab asks for.
        //
        // And it *paints* outward too, which no lens port in this lab does: the ring shadow is
        // `gaussianTail((ring - …) / 54)` of a field evaluated 200 px above the edge, so its two
        // tails reach about two 54 px sigmas past the silhouette, and the light bounce in
        // `highlight(…)` darkens the rim it lands on. Declaring only the sampling inset is what
        // makes a painter clip its own halo.
        Reach::sampling(Outsets::all(BEND + FRINGE + 8.0)).union(Reach::painting(Outsets::all(
            2.0 * RING_SIGMA,
        )))
    }
}
