// Responsibility: The glassen orb shader as an inline composite stage, with its uniform slots
// editable from the view.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::{half_extents, write_lanes};

const WGSL: &str = include_str!("../../../synthesis/wgpu/glassen/glass.wgsl");

/// `P[0].rgb`: glassen's own tint.
const TINT: [f32; 3] = [1.0, 1.0, 1.0];
/// `P[0].w`: how far the lens pulls the scene in, in core canvas px.
///
/// **Calibrated for the reference's orb, not for this element.** glassen's orb is a constant 300
/// core px radius on a fixed 1086 canvas, and every length in the shader — this, the fringe, the
/// four profile heights, the 54/6/108 px highlight heights, the 100 px outer fade, the 200 px ring
/// offset and the 54 px ring sigma — is measured in that space. This element is 280×200, so the
/// inscribed circle's radius is 100: the same numbers are three times larger *relative to the shape*,
/// which is why the live page reads as far stronger refraction and a much softer rim than the
/// reference at the same slider values. A faithful *appearance* would divide every length
/// above by 300; nothing does, on purpose, because that changes what the page draws.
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
/// `U[2].z`, the smooth-union smoothness.
const MERGE: f32 = 2000.0;
/// `U[2].w` at `t = 0`: the key light sits at `-pi/4`, i.e. up and to the left.
const LIGHT: f32 = -core::f32::consts::FRAC_PI_4;
/// `P[3].z`. The reference selects "a scene already drawn by the host" rather than a flat tint;
/// the lab's capture *is* the host scene, so `underlying` is the base tap.
const HOST_SCENE: f32 = 1.0;
/// The seven appearance controls the shader reads, in the order `GlassenUniforms` declares them.
///
/// **Five lanes, not eleven slots.** The reference uploads seven geometry `vec4`s and four
/// appearance `vec4`s; six of the geometry slots describe the smooth union's other three circles and
/// the orb's elastic pose, and this port has neither (the element is a box, so the field is one
/// inscribed circle and the pose is identity). Editing those six would edit nothing, so the port
/// keeps the one geometry lane it reads and all four appearance lanes.
///
/// Lane 0's first value is the circle radius in core px; `0` means "inscribe in the element", which
/// is what every stage in this lab does.
const DEFAULT_LANES: [[f32; 4]; 5] = [
    [0.0, MERGE, LIGHT, 0.0],
    [TINT[0], TINT[1], TINT[2], BEND],
    [FRINGE, SHADOW_ALPHA, SHADOW_SCALE, SHADOW_OFFSET],
    [RING, FACE_TINT, LUMINANCE_REMOVAL, SHINE],
    [DIFFUSE_AMOUNT, 0.0, HOST_SCENE, 0.0],
];

/// A lane as the shader declares it.
fn lane((x, y, z, w): (f32, f32, f32, f32)) -> [f32; 4] {
    [x, y, z, w]
}

/// glassen's five uniform lanes, edited from the view: one tuple per `vec4`, in the order the
/// shader's struct declares them.
///
/// ```
/// glassen=((0.0, 2000.0, -0.785398, 0.0),
///          (1.0, 1.0, 1.0, 100.0),
///          (12.0, 0.12, 180.0, 12.5),
///          (0.12, 0.05, 0.08, 0.4),
///          (0.008, 0.0, 1.0, 0.0))
/// ```
///
/// Five tuples rather than one flat list of twenty is also the only shape the DSL can carry: a prop
/// argument crosses the view as an `IntoProp` tuple, and those impls stop at five elements.
///
/// The useful ones are `p0.w` (the bend, i.e. refraction) and `p1.x` (the dispersion spread), both in
/// core canvas px — see `BEND` for what "core canvas px" is calibrated against.
#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(
    name = glassen,
    order = 700,
    ctor = new,
    args = (
        (f32, f32, f32, f32),
        (f32, f32, f32, f32),
        (f32, f32, f32, f32),
        (f32, f32, f32, f32),
        (f32, f32, f32, f32)
    )
)]
pub struct GlassenSlots {
    lanes: [[f32; 4]; 5],
}

impl GlassenSlots {
    /// One `vec4` per lane, in the order `GlassenUniforms` declares them.
    pub fn new(
        field: (f32, f32, f32, f32),
        p0: (f32, f32, f32, f32),
        p1: (f32, f32, f32, f32),
        p2: (f32, f32, f32, f32),
        p3: (f32, f32, f32, f32),
    ) -> Self {
        Self {
            lanes: [lane(field), lane(p0), lane(p1), lane(p2), lane(p3)],
        }
    }

    /// The reference's own numbers, which is what `lab-glassen=()` draws.
    fn reference() -> Self {
        Self {
            lanes: DEFAULT_LANES,
        }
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
        Self::reference()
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
        let half_size = half_extents(geo);
        let mut lanes = self.lanes;
        // The inscribed circle: the reference orb's shape, at this element's size. A positive radius
        // in the slot is taken as the author's own, so a `glassen=(...)` that states one is not
        // silently overruled.
        if lanes[0][0] <= 0.0 {
            lanes[0][0] = half_size[0].min(half_size[1]);
        }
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
        // Every length in the lanes is a core canvas unit, which is logical px by construction, so
        // the sampling reach is the refraction's own peak plus the fringe's: `bend * profile(…)`
        // never exceeds lane 1's `w`, and the dispersion spread never exceeds lane 2's `x`. The 8 is
        // the capture margin every stage in this lab asks for.
        //
        // And it *paints* outward too, which no lens port in this lab does: the ring shadow is
        // `gaussianTail((ring - …) / 54)` of a field evaluated 200 px above the edge, so its two
        // tails reach about two 54 px sigmas past the silhouette, and the light bounce in
        // `highlight(…)` darkens the rim it lands on. Declaring only the sampling inset is what
        // makes a painter clip its own halo.
        Reach::sampling(Outsets::all(self.lanes[1][3].abs() + self.lanes[2][0].abs() + 8.0))
            .union(Reach::painting(Outsets::all(2.0 * RING_SIGMA)))
    }
}

/// The card with no slots named, i.e. the reference's own numbers.
///
/// Ordered one *before* `glassen`, which is only observable if someone writes both on one node: the
/// prop that names its slots then wins, and no two props share an `ORDER` (a tie is visible as such
/// in the inspector, and this pair is never meant to tie).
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
        GlassenSlots::reference().paint(paint);
    }
}

/// The reference's numbers, through the same body as `glassen=(...)` — so `lab-glassen=()` keeps
/// drawing exactly what it drew before the slots became editable.
impl Pass for LabGlassen {
    fn body(&self) -> &'static str {
        WGSL
    }

    fn approximations(&self) -> &'static [Approximation] {
        GlassenSlots::reference().approximations()
    }

    fn param_lanes(&self) -> usize {
        GlassenSlots::reference().param_lanes()
    }

    fn params(&self, geo: &Geo, target: &mut [f32]) {
        GlassenSlots::reference().params(geo, target);
    }

    fn needs(&self) -> Needs {
        GlassenSlots::reference().needs()
    }

    fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        GlassenSlots::reference().backdrop_sigma(geo)
    }

    fn reach(&self, geo: &Geo) -> Reach {
        GlassenSlots::reference().reach(geo)
    }
}
