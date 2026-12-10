// Responsibility: The engine's own solid-colour pass, and the default selection band built from it.

//! The engine ships **one** material, on purpose. Everything richer — gradients, blur, glass,
//! outlines — is a stage in `riode-primitives`, and `riode-elements` must not depend on that crate.
//! But something still has to paint when a selectable run is asked to show a selection and the caller
//! supplied no material, and "the selection is invisible" is the one failure this project cannot
//! check by looking. So the fallback material lives here, next to `Chain`, where a leaf can reach it.
//!
//! The body of the shader is here with the pass, not in the stage library: a pass is the one
//! thing that knows which shader it is, so it carries the text and the composer asks it
//! (`Pass::body`). Core never compiles this — carrying a source is not carrying a rasterizer.
//!
//! The band is the only thing defaulted. A caret's colour is the *text ink*, which the engine does not
//! know; a caret painted in the wrong colour is worse than no caret, because an invisible one looks
//! like a broken field while a missing one looks like a read-only run.

use super::chain::Chain;
use super::color::Color;
use super::geo::Geo;
use super::pass::Pass;

/// The accent a selection falls back to: the focus ring's blue, so the two agree out of the box.
pub const DEFAULT_SELECTION_ACCENT: u32 = 0x0078D6;

/// Its alpha, ~30 %: the browser's *emphasized* strength, which is as opaque as a band can be before
/// it starts hiding the glyphs it exists to keep legible.
pub const DEFAULT_SELECTION_ALPHA: f32 = 0.30;

/// A flat colour, as a [`Pass`].
///
/// `param_lanes` is one `vec4<f32>` and `params` converts to linear light once, at the CPU
/// boundary, exactly as the primitive stages do — the render target re-encodes on store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub color: Color,
}

impl Solid {
    pub fn new(color: impl Into<Color>) -> Self {
        Self {
            color: color.into(),
        }
    }
}

/// The flat-colour stage: SDF coverage against the distance the geometry carries.
///
/// Named for what it is to this crate — a body — and not for the language it is written in, which
/// this crate is not allowed to name (see [`Pass::body`]).
pub const SOLID_BODY: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let coverage = sdf_coverage((*payload).dist);
    let src = uniforms;

    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

impl Pass for Solid {
    fn solid_color(&self) -> Option<Color> {
        Some(self.color)
    }

    fn body(&self) -> &'static str {
        SOLID_BODY
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        let linear = self.color.to_linear();
        for (slot, value) in lanes.iter_mut().zip([linear.r, linear.g, linear.b, linear.a]) {
            *slot = value;
        }
    }
}

/// The colour of the default band.
pub fn default_selection_color() -> Color {
    Color::hex_alpha(DEFAULT_SELECTION_ACCENT, DEFAULT_SELECTION_ALPHA)
}

thread_local! {
    /// One band, shared by every selectable run that did not author one.
    ///
    /// A `Chain` is an `Arc` of passes and clones for free, so the cache exists only to keep the
    /// per-frame paint path from building an `Arc` per node.
    static DEFAULT_BAND: Chain = Chain::collect([Solid::new(default_selection_color())]);
}

/// The material a selectable run paints behind its span when the caller supplied none.
pub fn default_selection_fill() -> Chain {
    DEFAULT_BAND.with(Chain::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_band_is_a_visible_but_not_opaque_blue() {
        let color = default_selection_color();
        assert!(color.a > 0.0, "a band nobody can see is not a band");
        assert!(color.a < 1.0, "an opaque band hides the glyphs it marks");
        assert_eq!(color.a, DEFAULT_SELECTION_ALPHA);
    }

    #[test]
    fn the_solid_pass_writes_one_linear_vec4() {
        let pass = Solid::new(Color::hex_alpha(0xFFFFFF, 0.5));
        assert_eq!(pass.param_lanes(), 4);
        let mut lanes = [0.0f32; 4];
        pass.params(&Geo::default(), &mut lanes);
        // White is white in linear light; the alpha crosses unchanged.
        assert!((lanes[0] - 1.0).abs() < 1e-5, "r = {}", lanes[0]);
        assert!((lanes[3] - 0.5).abs() < 1e-5, "a = {}", lanes[3]);
        // A mid grey is *not* its sRGB byte in linear light: that conversion is the whole contract.
        let mut mid = [0.0f32; 4];
        Solid::new(Color::hex(0x808080)).params(&Geo::default(), &mut mid);
        assert!(mid[0] < 0.5, "0x80 must linearise below half, not stay at 0.502");
        assert!(mid[0] > 0.2);
    }

    /// A short slice must not panic: the composer always hands a pass `param_lanes()` of them, but
    /// a lane write has no way to overrun one either, which is the point of counting lanes.
    #[test]
    fn a_short_lane_slice_is_filled_as_far_as_it_goes() {
        let mut lanes = [0.0f32; 2];
        Solid::new(Color::WHITE).params(&Geo::default(), &mut lanes);
        assert_eq!(lanes, [1.0, 1.0]);
    }
}
