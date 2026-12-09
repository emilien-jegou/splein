// Responsibility: Apple's variable blur (`scroll_edge`) as an inline composite stage.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode::prelude::*;

use super::write_lanes;

const WGSL: &str = include_str!("../../../synthesis/wgpu/react-native-scroll-edge/glass.wgsl");

/// The band the ramp runs over, logical px. The reference has no opinion — the *mask texture*
/// does, which is why this is the one number a caller has to state.
const BAND: f32 = 140.0;
/// `scrollEdgeEffectThreshold`. Below it the mask is clamped off, so the blur starts a little way
/// in from the edge rather than right at it.
const THRESHOLD: f32 = 0.15;
/// `uMaxRadius`. The port converts it to the sigma the pyramid is asked for, at
/// `blurLOD`'s own ratio of a 4-tap box at `±radius * 0.5`.
const MAX_RADIUS: f32 = 70.0;
/// `radius → sigma`. The reference's `crossTap` is a 4-tap box at `±radius * 0.5` mixed with a
/// second row at `±radius`; a box of that width is a gaussian of about `radius * 0.5`.
const RADIUS_TO_SIGMA: f32 = 0.5;
/// `uStyle`: `0` soft (`smoothstep` from the threshold), `1` hard (`step` at it).
const STYLE_SOFT: f32 = 0.0;
/// Which edge the ramp runs from: `0` top, `1` bottom, `2` left, `3` right. The lab card sits on
/// the content's bottom edge, the way a tab bar does.
const EDGE_BOTTOM: f32 = 1.0;
const OPACITY: f32 = 1.0;

#[derive(Clone, Copy, Debug, ViewProps)]
#[prop(name = lab_scroll_edge, order = 800, ctor = new, args = ())]
pub struct LabScrollEdge;

impl LabScrollEdge {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LabScrollEdge {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplyGroupProp for LabScrollEdge {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self),
            None => Chain::from(self),
        });
    }
}

impl Pass for LabScrollEdge {
    fn body(&self) -> &'static str {
        WGSL
    }

    fn param_lanes(&self) -> usize {
        8
    }

    fn params(&self, _geo: &Geo, target: &mut [f32]) {
        let lanes = [
            [BAND, THRESHOLD, MAX_RADIUS * RADIUS_TO_SIGMA, STYLE_SOFT],
            [EDGE_BOTTOM, OPACITY, 0.0, 0.0],
        ];
        write_lanes(target, &lanes);
    }

    /// The pass reads the parent capture, and both levels of it: the blurred one for the ramp and
    /// the sharp one for the cross-fade's head.
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        MAX_RADIUS * RADIUS_TO_SIGMA
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        // A sigma-s blur at a point is a gaussian of that width, so the capture has to carry
        // content three sigmas past the element for the band nearest the edge to be right.
        Reach::sampling(Outsets::all(3.0 * MAX_RADIUS * RADIUS_TO_SIGMA))
    }
}
