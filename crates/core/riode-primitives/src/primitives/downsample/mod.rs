// Responsibility: The Gaussian kernel a capture's level chain is built with: its own WGSL and taps.

mod imports {
    pub(super) use crate::CAPTURE_TAP_SPACING;
}

use self::imports::*;

/// The kernel's body, with the tap spacing still a placeholder.
pub const DOWNSAMPLE_WGSL: &str = include_str!("downsample.wgsl");

/// The kernel's module, with the tap spacing it runs at substituted in.
///
/// One number decides both this constant and the sigma a level holds
/// (`riode_primitives::CAPTURE_SIGMA`), so it is read here rather than restated in the engine: a
/// shader that ran at a spacing the host did not derive the level map from would still blur, it
/// would simply hold the wrong sigma and `blur_lod` would pick the wrong level.
#[must_use]
pub fn downsample_source() -> String {
    let source = DOWNSAMPLE_WGSL.replace("__TAP_SPACING__", &format!("{CAPTURE_TAP_SPACING:.1}"));
    debug_assert!(
        !source.contains("__TAP_SPACING__"),
        "downsample.wgsl lost its tap-spacing placeholder"
    );
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spacing the shader runs at is the one the level map was derived from.
    #[test]
    fn the_kernel_runs_at_the_spacing_the_level_map_derives_from() {
        let source = downsample_source();
        assert!(
            source.contains(&format!("const TAP_SPACING: f32 = {CAPTURE_TAP_SPACING:.1};")),
            "the kernel must carry the host's tap spacing, not its own"
        );
        assert_eq!(
            CAPTURE_TAP_SPACING % 2.0,
            1.0,
            "odd spacing puts every tap on a texel boundary, which is what the sampler's \
             bilinear reconstruction averages for the diagonal arms"
        );
        assert!(
            CAPTURE_TAP_SPACING >= 3.0,
            "at one texel of spacing a doubling is not band-limited to its own grid: the level \
             draws its texel lattice instead of a blur"
        );
    }

    /// And the module it produces is valid WGSL, at the spacing it is built with.
    #[test]
    fn the_kernel_module_validates() {
        let module = naga::front::wgsl::parse_str(&downsample_source()).expect("valid WGSL");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator.validate(&module).expect("valid module");
    }
}
