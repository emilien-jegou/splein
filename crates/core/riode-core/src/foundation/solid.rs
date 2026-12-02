// Responsibility: The engine's own solid-colour pass, and the default selection band built from it.

//! The engine ships **one** material, on purpose. Everything richer — gradients, blur, glass,
//! outlines — is a stage in `riode-primitives`, and `riode-elements` must not depend on that crate.
//! But something still has to paint when a selectable run is asked to show a selection and the caller
//! supplied no material, and "the selection is invisible" is the one failure this project cannot
//! check by looking. So the fallback material lives here, next to `Chain`, where a leaf can reach it.
//!
//! The band is the only thing defaulted. A caret's colour is the *text ink*, which the engine does not
//! know; a caret painted in the wrong colour is worse than no caret, because an invisible one looks
//! like a broken field while a missing one looks like a read-only run.

use super::chain::Chain;
use super::color::Color;
use super::geo::Geo;
use super::pass::Pass;

/// The WGSL body of a solid pass.
///
/// Straight alpha over the payload the previous passes wrote, weighted by the shape's SDF coverage —
/// the same contract `riode-primitives::fill::Fill` implements, written out here so the engine's
/// fallback cannot drift from it.
pub const SOLID_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let coverage = sdf_coverage((*payload).dist);
    let src = uniforms;

    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

/// The accent a selection falls back to: the focus ring's blue, so the two agree out of the box.
pub const DEFAULT_SELECTION_ACCENT: u32 = 0x0078D6;

/// Its alpha, ~30 %: the browser's *emphasized* strength, which is as opaque as a band can be before
/// it starts hiding the glyphs it exists to keep legible.
pub const DEFAULT_SELECTION_ALPHA: f32 = 0.30;

/// A flat colour, as a [`Pass`].
///
/// `uniform_size` is one `vec4<f32>` and `write_uniforms` converts to linear light once, at the CPU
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

impl Pass for Solid {
    fn solid_color(&self) -> Option<Color> {
        Some(self.color)
    }

    fn wgsl(&self) -> &'static str {
        SOLID_WGSL
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        let linear = self.color.to_linear();
        for (lane, value) in [linear.r, linear.g, linear.b, linear.a].iter().enumerate() {
            let at = lane * 4;
            if let Some(slot) = buffer.get_mut(at..at + 4) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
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
        assert_eq!(pass.uniform_size(), 16);
        let mut buffer = [0u8; 16];
        pass.write_uniforms(&Geo::default(), &mut buffer);
        let lane = |at: usize| f32::from_le_bytes([buffer[at], buffer[at + 1], buffer[at + 2], buffer[at + 3]]);
        // White is white in linear light; the alpha crosses unchanged.
        assert!((lane(0) - 1.0).abs() < 1e-5, "r = {}", lane(0));
        assert!((lane(12) - 0.5).abs() < 1e-5, "a = {}", lane(12));
        // A mid grey is *not* its sRGB byte in linear light: that conversion is the whole contract.
        let mut mid = [0u8; 16];
        Solid::new(Color::hex(0x808080)).write_uniforms(&Geo::default(), &mut mid);
        let linear = f32::from_le_bytes([mid[0], mid[1], mid[2], mid[3]]);
        assert!(linear < 0.5, "0x80 must linearise below half, not stay at 0.502");
        assert!(linear > 0.2);
    }

    /// A short buffer must not panic: uniform buffers are sized from `uniform_size`, but a caller
    /// assembling one by hand is exactly the case that would find the panic in production.
    #[test]
    fn a_short_uniform_buffer_is_ignored_rather_than_fatal() {
        Solid::new(Color::WHITE).write_uniforms(&Geo::default(), &mut [0u8; 6]);
    }
}
