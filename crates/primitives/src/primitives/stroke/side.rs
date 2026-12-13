// Responsibility: A rule on one edge of a box — the pass behind `stroke-t/r/b/l/x/y` — as one band
// per named edge, cut out of the box's own space instead of straddling its outline.

//! [`Stroke`](super::Stroke) straddles the outline: half of it lies outside the box. That is what a
//! border is, and it is the wrong picture for the rule a list row puts under itself, or the one a
//! table draws between two columns — those are *inside* the box, they never grow it, and they say
//! which edge they belong to instead of "all four, please".
//!
//! So this is a band, not a stroke: it is cut from the box's interior, its edges are the box's own,
//! and the sides it paints are a **mask**. `stroke-x` is not a second kind of rule — it is the same
//! band asked for on two edges, which is also why the two never double up where they meet.

use super::imports::write_lanes;
use riode_core::foundation::{Chain, Color, Geo, Measure, Outsets, Pass, Reach};
use riode_core::reactive::prop::{IntoProp, Prop};

/// Which edges a rule covers, as a bit per side.
///
/// A `u8` behind a newtype rather than four variants: a rule may cover two opposite edges, and the
/// pass is one draw either way. The bits are the ones the shader reads, in the order
/// top/right/bottom/left, so the mask travels to the GPU as one number.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sides(u8);

impl Sides {
    /// The top edge.
    pub const TOP: Self = Self(1);
    /// The right edge.
    pub const RIGHT: Self = Self(2);
    /// The bottom edge.
    pub const BOTTOM: Self = Self(4);
    /// The left edge.
    pub const LEFT: Self = Self(8);
    /// Both horizontal edges — `stroke-y`.
    pub const HORIZONTAL: Self = Self(1 | 4);
    /// Both vertical edges — `stroke-x`.
    pub const VERTICAL: Self = Self(2 | 8);

    /// This set plus another, which is how `stroke-x` names its two edges.
    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The mask the shader reads.
    pub const fn mask(self) -> u8 {
        self.0
    }

    /// Whether `side` is in this set.
    pub const fn has(self, side: Self) -> bool {
        self.0 & side.0 != 0
    }
}

/// A rule covering `sides` of a box, `width` long, painted in `color`.
#[derive(Clone, Debug, PartialEq)]
pub struct SideStroke {
    /// The edges this rule covers.
    pub sides: Sides,
    /// The band's width with the unit it was written in — `1px` is a device pixel of the surface.
    pub width: Measure,
    pub color: Color,
}

impl SideStroke {
    /// A band `width` **points** wide on `sides` — the computed door.
    pub fn new(sides: Sides, width: f32, color: impl Into<Color>) -> Self {
        Self {
            sides,
            width: width.into(),
            color: color.into(),
        }
    }
}

/// The band test for one edge, in the box's own device-pixel space.
///
/// `local` is the fragment in the element's box (`[0, box]` inside it) and `width` is already in
/// device pixels, so the same code covers every scale: a `1px` rule is one pixel because
/// [`params`] divided the surface's factor out, not because this knows what a pixel is.
const SIDE_STROKE_WGSL: &str = r#"// pass-uniforms: SideStrokeUniforms
struct SideStrokeUniforms {
    color: vec4<f32>,
    // x: width in points, y: the side mask, z/w: spare.
    geometry: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: SideStrokeUniforms) {
    let width = uniforms.geometry.x * geo.dpr;
    let mask = i32(uniforms.geometry.y);
    let box = element_box();
    // The box's own edges, not the grown quad: a band is cut from the interior, so `local` reaching
    // the box is the whole of its geometry.
    let from_top = (*payload).local.y;
    let from_right = box.z - (*payload).local.x;
    let from_bottom = box.w - (*payload).local.y;
    let from_left = (*payload).local.x;

    var coverage = 0.0;
    if ((mask & 1) != 0) {
        coverage = max(coverage, sdf_coverage(from_top - width));
    }
    if ((mask & 2) != 0) {
        coverage = max(coverage, sdf_coverage(from_right - width));
    }
    if ((mask & 4) != 0) {
        coverage = max(coverage, sdf_coverage(from_bottom - width));
    }
    if ((mask & 8) != 0) {
        coverage = max(coverage, sdf_coverage(from_left - width));
    }

    let src = uniforms.color;
    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

impl Pass for SideStroke {
    fn body(&self) -> &'static str {
        SIDE_STROKE_WGSL
    }

    /// Nothing paints outside the box, so the coverage region does not grow: a rule that made the
    /// box bigger would be the outline this exists to be distinguishable from.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::painting(Outsets::ZERO)
    }

    fn param_lanes(&self) -> usize {
        8 // vec4<f32> colour, then width / mask / two spare
    }

    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        let lin = self.color.to_linear();
        write_lanes(lanes, 0, &[lin.r, lin.g, lin.b, lin.a]);
        // The width in points, for the reason the outline states: the shader scales it by
        // `geo.dpr`, so a device unit is `1 / density` points and stays one pixel.
        write_lanes(
            lanes,
            4,
            &[
                self.width.points(geo.density),
                f32::from(self.sides.mask()),
                0.0,
                0.0,
            ],
        );
    }
}

impl IntoProp<Chain> for SideStroke {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}

#[cfg(test)]
mod side_tests {
    use super::*;
    use riode_core::foundation::Finite;

    /// The band's width is the payload's, resolved against the surface exactly as a stroke's is.
    #[test]
    fn a_device_width_resolves_against_the_surface() {
        let rule = SideStroke {
            sides: Sides::BOTTOM,
            width: Measure::Pixels(Finite::constant(1.0)),
            color: Color::WHITE,
        };
        for density in [1.0_f32, 1.5, 2.0, 3.0] {
            let mut lanes = [0.0f32; 8];
            rule.params(&Geo::default().with_density(density), &mut lanes);
            assert!(
                (lanes[4] * density - 1.0).abs() < 1e-6,
                "at density {density} a 1px rule is {} points",
                lanes[4]
            );
            assert_eq!(lanes[5], 4.0, "the shader reads the bottom bit");
        }
    }

    /// A rule paints nothing outside the box, which is what makes it a separator rather than a
    /// border: growing the coverage region would let it draw past the box it belongs to.
    #[test]
    fn a_rule_does_not_grow_the_box() {
        let rule = SideStroke::new(Sides::TOP, 2.0, Color::WHITE);
        assert_eq!(rule.reach(&Geo::default()), Reach::painting(Outsets::ZERO));
    }

    /// The two-edge spellings are the two bits, in the order the shader reads them.
    #[test]
    fn the_two_edge_spellings_are_two_bits() {
        assert_eq!(Sides::VERTICAL.mask(), 2 | 8);
        assert_eq!(Sides::HORIZONTAL.mask(), 1 | 4);
        assert!(Sides::HORIZONTAL.has(Sides::TOP));
        assert!(!Sides::HORIZONTAL.has(Sides::LEFT));
        assert_eq!(
            Sides::TOP.and(Sides::BOTTOM).mask(),
            Sides::HORIZONTAL.mask()
        );
    }
}
