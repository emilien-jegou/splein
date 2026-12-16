// Responsibility: The coverage stages a mask is built from.

mod imports {
    pub(super) use crate::foundation::uniform::write_lanes;
}

mod dots;
pub use dots::{MaskDots, MASK_DOTS_WGSL};
mod inset;
pub use inset::{MaskInset, MASK_INSET_WGSL};
mod polygon;
pub use polygon::{MaskPolygon, MASK_POLYGON_WGSL};
mod stroke;
pub use stroke::{MaskStroke, MASK_STROKE_WGSL};

use imports::write_lanes;
use riode_core::foundation::{Approximation, Geo, Pass};

/// A rounded-box coverage mask: covers inside its node's box, feathering inward.
///
/// The box is the node's own: a mask does not carry a rect, because it cuts the paint it is
/// attached to and nothing else. `radius` and `feather` are logical px, scaled by the frame's
/// density like every other authored length.
pub const MASK_BOX_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = vec2<f32>(geo.content_width, geo.content_height) * 0.5;
    // `uv` is the box's own normalized coordinate in every phase, which is what makes one mask
    // stage usable from a surface pass and from a layer composite without a second body.
    let p = ((*payload).uv - vec2<f32>(0.5)) * half_dim * 2.0;
    // A percentage radius follows the box's short side, which is what keeps a rounded silhouette's
    // corners the same fraction of the shape through a resize; a length is scaled by the density and
    // stays the size it was written.
    let r = select(
        uniforms.x * geo.dpr,
        uniforms.x * 0.01 * min(half_dim.x, half_dim.y),
        uniforms.z > 0.5,
    );
    let q = abs(p) - half_dim + vec2<f32>(r, r);
    let dist = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let feather = uniforms.y * geo.dpr;
    let width = select(sdf_footprint(dist), max(feather, 1e-5), feather > 0.0);
    let cov = sdf_coverage_at(dist, width);
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A rounded box, feathered by `feather` logical px.
///
/// The radius is a length unless it states otherwise: [`MaskBox::relative`] is the percentage form,
/// and it is the one a silhouette wants, because a corner stated in points pinches as its box grows
/// while a corner stated as a fraction of the box does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskBox {
    pub radius: f32,
    /// Whether `radius` is a percentage of the box's short side rather than a length.
    pub relative: bool,
    pub feather: f32,
}

impl MaskBox {
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            relative: false,
            feather: 0.0,
        }
    }

    /// A radius that is `percent` of the box's short side: `MaskBox::relative(30.0)` is `box(30%)`.
    pub fn relative(percent: f32) -> Self {
        Self {
            radius: percent,
            relative: true,
            feather: 0.0,
        }
    }

    /// Feather the edge across `feather` logical px instead of one device pixel.
    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }
}

impl Pass for MaskBox {
    fn body(&self) -> &'static str {
        MASK_BOX_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        // The radius's unit rides the third lane: the body has no other way to ask, and a flag
        // appended to the struct would be a lane either way.
        let relative = if self.relative { 1.0 } else { 0.0 };
        write_lanes(lanes, 0, &[self.radius, self.feather, relative, 0.0]);
    }
}

/// An elliptical coverage mask, inscribed in the node's box.
///
/// The distance is the normalised radial field scaled by the box's minor half-extent, so the
/// feather is honest along the minor axis and wider along the major one. Naming that is the point
/// of [`Approximation::AnisotropicEllipse`]: an exact ellipse distance costs a quartic and buys
/// nothing a mask edge can show.
pub const MASK_ELLIPSE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = max(vec2<f32>(geo.content_width, geo.content_height) * 0.5, vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * half_dim * 2.0;
    let dist = (length(p / half_dim) - 1.0) * min(half_dim.x, half_dim.y);
    let feather = uniforms.x * geo.dpr;
    let width = select(sdf_footprint(dist), max(feather, 1e-5), feather > 0.0);
    let cov = sdf_coverage_at(dist, width);
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// An ellipse, feathered by `feather` logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskEllipse {
    pub feather: f32,
}

impl MaskEllipse {
    pub fn new() -> Self {
        Self { feather: 0.0 }
    }

    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }
}

impl Default for MaskEllipse {
    fn default() -> Self {
        Self::new()
    }
}

impl Pass for MaskEllipse {
    fn body(&self) -> &'static str {
        MASK_ELLIPSE_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lanes(lanes, 0, &[self.feather, 0.0, 0.0, 0.0]);
    }

    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::AnisotropicEllipse]
    }
}

/// A diagonal band across the node's box, measured in logical px.
///
/// Not a shape: a band is what a mask needs to cut a stripe out of another mask, and it is cheaper
/// to say `angle` and `width` than to build a rotated rect and carry its transform into the mask.
pub const MASK_BAND_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = max(vec2<f32>(geo.content_width, geo.content_height) * 0.5, vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * half_dim * 2.0;
    let dir = vec2<f32>(cos(uniforms.x), sin(uniforms.x));
    // Distance across the band, in device px: the projection onto the band's normal, less half
    // its width.
    let across = dot(p, vec2<f32>(-dir.y, dir.x));
    let dist = abs(across) - uniforms.y * geo.dpr * 0.5;
    let feather = uniforms.z * geo.dpr;
    let width = select(sdf_footprint(dist), max(feather, 1e-5), feather > 0.0);
    let cov = sdf_coverage_at(dist, width);
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A band `width` logical px wide at `angle` radians, feathered by `feather`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskBand {
    pub angle: f32,
    pub width: f32,
    pub feather: f32,
}

impl MaskBand {
    pub fn new(angle: f32, width: f32) -> Self {
        Self {
            angle,
            width,
            feather: 0.0,
        }
    }

    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }
}

impl Pass for MaskBand {
    fn body(&self) -> &'static str {
        MASK_BAND_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lanes(lanes, 0, &[self.angle, self.width, self.feather, 0.0]);
    }
}

/// The `mask=` grammar, read as a value — the twin of `mask="…"` and of `mask!`.
///
/// Named `parse_mask` rather than `parse` because this module is glob re-exported at
/// `primitives::*`, and a bare `parse` there would be a name nobody could look up.
///
/// The parser is `riode-grammar::mask`'s, the same one the attribute reads: the three shapes, their
/// arities, the optional feathers and the three combinators are one answer for both doors. It is a
/// free function rather than a `FromStr` on `Mask` because `Mask` is `riode-core`'s type and the
/// stages — `MaskBox`, `MaskEllipse`, `MaskBand` — are this crate's: only here can both be named.
///
/// A malformed expression is a dev failure, never a silent no-op mask: it panics in debug and covers
/// nothing in release. A mask that quietly stopped masking reads as a paint bug.
pub fn parse_mask(input: &str) -> riode_core::foundation::Mask {
    match try_parse_mask(input) {
        Ok(mask) => mask,
        Err(message) => {
            debug_assert!(false, "invalid mask `{input}`: {message}");
            empty_mask()
        }
    }
}

/// The same parse, answering instead of asserting.
///
/// The two doors differ only in what a bad string does. `parse_mask` is the checked path — the
/// attribute refused the literal while compiling — so a failure there is a dev bug and says so.
/// This one is for a *live* value: a `{hole}` in `mask=` re-reads its text whenever the signal
/// changes, and a value that stops parsing should fall back to a mask that cuts nothing rather than
/// assert in the middle of a frame.
pub fn try_parse_mask(input: &str) -> Result<riode_core::foundation::Mask, String> {
    let spec = riode_primitives_grammar::mask::parse(input).map_err(|error| error.to_string())?;
    // The first term opens the mask; each pair then folds into it, in the grammar's order.
    let mut mask = open(spec.first);
    for (op, term) in spec.rest {
        mask = fold(mask, op, term);
    }
    Ok(mask)
}

/// The mask that covers nothing — `parse_mask`'s fallback, and a holed value's.
///
/// A box feathered across the whole plane is the only honest answer for "a mask this build does not
/// understand": a mask that quietly stopped masking would read as a paint bug.
pub fn empty_mask() -> riode_core::foundation::Mask {
    riode_core::foundation::Mask::new(MaskBox::new(0.0).feather(1e9))
}

/// A mask that starts from one term.
///
/// One function per shape rather than a closure returning `impl Pass`: the stages are three
/// different types, and `Mask::new` is generic over the pass, so the choice has to be made where the
/// concrete type is still known.
fn open(term: riode_primitives_grammar::mask::Term) -> riode_core::foundation::Mask {
    use riode_primitives_grammar::mask::Term;
    match term {
        Term::Box {
            radius,
            relative,
            feather,
        } => riode_core::foundation::Mask::new(boxed_stage(radius, relative, feather)),
        Term::Ellipse { feather } => {
            riode_core::foundation::Mask::new(ellipse_stage(feather))
        }
        Term::Band {
            angle,
            width,
            feather,
        } => riode_core::foundation::Mask::new(band_stage(angle, width, feather)),
        Term::Polygon { points } => {
            riode_core::foundation::Mask::new(polygon_stage(&points))
        }
        Term::Stroke { width, points } => {
            riode_core::foundation::Mask::new(stroke_stage(width, &points))
        }
        Term::Inset { edges, radius } => {
            riode_core::foundation::Mask::new(inset_stage(edges, radius))
        }
        Term::Dots {
            pitch,
            radius,
            offset,
        } => riode_core::foundation::Mask::new(dots_stage(pitch, radius, offset)),
    }
}

/// `mask` with one more term folded into it.
fn fold(
    mask: riode_core::foundation::Mask,
    op: riode_primitives_grammar::mask::Op,
    term: riode_primitives_grammar::mask::Term,
) -> riode_core::foundation::Mask {
    use riode_primitives_grammar::mask::Term;
    match term {
        Term::Box {
            radius,
            relative,
            feather,
        } => combine(mask, op, boxed_stage(radius, relative, feather)),
        Term::Ellipse { feather } => combine(mask, op, ellipse_stage(feather)),
        Term::Band {
            angle,
            width,
            feather,
        } => combine(mask, op, band_stage(angle, width, feather)),
        Term::Polygon { points } => combine(mask, op, polygon_stage(&points)),
        Term::Stroke { width, points } => combine(mask, op, stroke_stage(width, &points)),
        Term::Inset { edges, radius } => combine(mask, op, inset_stage(edges, radius)),
        Term::Dots {
            pitch,
            radius,
            offset,
        } => combine(mask, op, dots_stage(pitch, radius, offset)),
    }
}

/// The mask a combination word means.
fn combine(
    mask: riode_core::foundation::Mask,
    op: riode_primitives_grammar::mask::Op,
    stage: impl Pass + 'static,
) -> riode_core::foundation::Mask {
    use riode_primitives_grammar::mask::Op;
    match op {
        Op::Union => mask.union(stage),
        Op::Intersect => mask.intersect(stage),
        Op::Subtract => mask.subtract(stage),
    }
}

fn boxed_stage(radius: f32, relative: bool, feather: Option<f32>) -> MaskBox {
    let placed = if relative {
        MaskBox::relative(radius)
    } else {
        MaskBox::new(radius)
    };
    match feather {
        Some(feather) => placed.feather(feather),
        None => placed,
    }
}

fn ellipse_stage(feather: Option<f32>) -> MaskEllipse {
    match feather {
        Some(feather) => MaskEllipse::new().feather(feather),
        None => MaskEllipse::new(),
    }
}

fn band_stage(angle: f32, width: f32, feather: Option<f32>) -> MaskBand {
    match feather {
        Some(feather) => MaskBand::new(angle, width).feather(feather),
        None => MaskBand::new(angle, width),
    }
}

fn polygon_stage(points: &[riode_primitives_grammar::mask::Point]) -> MaskPolygon {
    MaskPolygon::new(points.iter().map(|point| (point.x, point.y)))
}

fn stroke_stage(width: f32, points: &[riode_primitives_grammar::mask::Point]) -> MaskStroke {
    MaskStroke::new(width, points.iter().map(|point| (point.x, point.y)))
}

fn dots_stage(pitch: f32, radius: f32, offset: Option<(f32, f32)>) -> MaskDots {
    let dots = MaskDots::new(pitch, radius);
    match offset {
        Some((x, y)) => dots.offset(x, y),
        None => dots,
    }
}

fn inset_stage(edges: [f32; 4], radius: Option<f32>) -> MaskInset {
    let inset = MaskInset::new(edges);
    match radius {
        Some(radius) => inset.radius(radius),
        None => inset,
    }
}

#[cfg(test)]
mod mask_grammar_tests {
    use super::*;

    /// The twin and the constructor form build the same stage list, so a mask declared in a theme
    /// file cuts what the attribute would have cut.
    #[test]
    fn the_twin_agrees_with_the_constructors() {
        let parsed = parse_mask("box(24) minus band(45, 40)");
        let built = riode_core::foundation::Mask::new(MaskBox::new(24.0))
            .subtract(MaskBand::new(45.0, 40.0));
        assert_eq!(parsed.stages().len(), built.stages().len());

        let feathered = parse_mask("box(24, 8)");
        let by_hand = riode_core::foundation::Mask::new(MaskBox::new(24.0).feather(8.0));
        assert_eq!(feathered.stages().len(), by_hand.stages().len());

        // `ellipse` alone is a whole mask, parentheses optional.
        assert_eq!(parse_mask("ellipse").stages().len(), 1);
        assert_eq!(parse_mask("box(4) and ellipse plus band(0, 12)").stages().len(), 3);
    }

    /// A percentage radius says so in its own lane, and both doors build the same stage.
    ///
    /// The flag is a lane rather than a second stage because the body is one body: a stage that
    /// reported a length where a percentage was written would not fail to compile, it would pinch
    /// the corners of a resized shape — which is the kind of bug a picture shows and a type never
    /// will.
    #[test]
    fn a_relative_radius_says_so_in_its_lane() {
        let by_text = boxed_stage(30.0, true, Some(4.0));
        let by_hand = MaskBox::relative(30.0).feather(4.0);
        assert_eq!(by_text, by_hand);

        let mut lanes = [0.0f32; 4];
        by_hand.params(&Geo::default(), &mut lanes);
        assert_eq!(lanes, [30.0, 4.0, 1.0, 0.0], "radius / feather / relative");
        assert!(
            MASK_BOX_WGSL.contains("uniforms.z > 0.5"),
            "the body reads the flag the host writes"
        );

        let mut length = [0.0f32; 4];
        MaskBox::new(12.0).params(&Geo::default(), &mut length);
        assert_eq!(length, [12.0, 0.0, 0.0, 0.0]);
    }
}
