// Responsibility: The resampler policy: how a sampled grid is reconstructed onto another grid.

use super::narrow::{self, Rounding};

/// How a source grid is reconstructed onto a destination grid.
///
/// The presentation blit is where a supersampled frame meets the swapchain, and a filtered tap is
/// not a general downsampler. At a ratio of exactly two it happens to be one — the destination
/// centre lands on the corner between four source texels and the bilinear weights come out even —
/// which is why the defect hides in the one configuration everybody tests. At a ratio of 1.5 the
/// tap reads two or three texels with weights that alternate along the scanline, and a
/// one-texel pattern comes back as an alternating one: the supersample, spent and then thrown
/// away.
///
/// So the ratio decides the filter, and the filter is named. Nearest is deliberately absent:
/// nothing in this tree wants to point-sample the frame — the samples have already been paid for.
/// A source that genuinely must not be interpolated (an atlas, a glyph mask) is read with
/// `textureLoad` by the pass that owns it, not resolved through the presentation boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resample {
    /// One filtered tap. The identity at a ratio of one, and the upsample below it.
    #[default]
    Bilinear,
    /// An axis-aligned box average, each source texel weighted by how much of the destination
    /// pixel's footprint it covers.
    Box {
        /// Texels the box can touch, per axis. A superset of the footprint: the shader drops the
        /// ones the footprint reaches with no coverage.
        taps: u32,
    },
}

impl Resample {
    /// The widest box the blit will average.
    ///
    /// The loop bound is a shader *override*, so this is a cost choice rather than a shape of the
    /// code: nine taps span a footprint of eight texels, which is the widest ratio anything asks
    /// for ([`Self::MAX_RATIO`]). Cost is quadratic in it — 81 `textureLoad`s per destination
    /// pixel at nine — and it is paid only by a target that declares such a ratio, so the ceiling
    /// moves when something needs it to rather than ahead of that.
    pub const MAX_TAPS: u32 = 9;

    /// The widest source-to-destination ratio these taps cover with a texel to spare.
    ///
    /// `ceil(ratio) + 1` taps, capped at [`Self::MAX_TAPS`], so the ceiling is one below the tap
    /// count. A declaration above it under-covers its footprint — the box would integrate a
    /// narrower area than the pixel asked about, which is aliasing with extra steps — so callers
    /// that accept a ratio from a paint refuse above this rather than clamp to it.
    pub const MAX_RATIO: f32 = (Self::MAX_TAPS - 1) as f32;

    /// Under what ratio a tap is the right answer rather than a box.
    ///
    /// One texel per texel is the identity, and a hair above it is the identity plus rounding: a
    /// box there would be a blur of the frame the user drew.
    pub const TAP_RATIO: f32 = 1.02;

    /// The policy for a source-to-destination ratio, in source texels per destination texel.
    ///
    /// Every ratio above one gets the box — not only the whole numbers. That is the whole point:
    /// the fractional cases are where the filtered tap is wrong, and a policy that only handled
    /// the integers would fix the case that was never broken.
    #[must_use]
    pub fn for_ratio(ratio: f32) -> Self {
        if !(ratio.is_finite() && ratio > Self::TAP_RATIO) {
            return Self::Bilinear;
        }
        let taps = narrow::bounded(ratio + 1.0, Self::MAX_TAPS, Rounding::Ceil);
        Self::Box { taps }
    }

    /// The taps per axis, for the shader's override.
    #[must_use]
    pub fn taps(self) -> u32 {
        match self {
            Self::Bilinear => 1,
            Self::Box { taps } => taps,
        }
    }

    /// The word a trace prints, stable enough to grep.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bilinear => "bilinear",
            Self::Box { .. } => "box",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Resample;

    /// The fractional ratio is the one the defect lives in: the filtered tap reads two texels with
    /// weights that alternate along the scanline.
    #[test]
    fn a_fractional_downsample_is_a_box() {
        assert_eq!(Resample::for_ratio(1.5), Resample::Box { taps: 3 });
        assert_eq!(Resample::for_ratio(1.25), Resample::Box { taps: 3 });
        assert_eq!(Resample::for_ratio(2.5), Resample::Box { taps: 4 });
    }

    /// The identity is not a box: a blur of the frame the user drew would be a regression in the
    /// name of a fix.
    #[test]
    fn a_tap_keeps_the_frame_it_was_given() {
        for ratio in [0.0, 0.5, 1.0, 1.02] {
            assert_eq!(
                Resample::for_ratio(ratio),
                Resample::Bilinear,
                "a ratio of {ratio} is not a downsample"
            );
        }
        assert_eq!(Resample::for_ratio(f32::NAN), Resample::Bilinear);
    }

    /// The taps cover the footprint with a texel to spare, and stop where the blit's loop does.
    #[test]
    fn the_box_covers_its_footprint_and_stops_at_the_widest_tap() {
        assert_eq!(Resample::for_ratio(2.0), Resample::Box { taps: 3 });
        assert_eq!(Resample::for_ratio(4.0), Resample::Box { taps: 5 });
        // The ceiling is the tap count minus one: a footprint of 8 reaches 9 texels.
        assert_eq!(Resample::for_ratio(8.0), Resample::Box { taps: 9 });
        assert_eq!(Resample::for_ratio(8.0).taps(), Resample::MAX_TAPS);
        assert_eq!(Resample::MAX_RATIO, 8.0);
        // Past it the box would under-cover, so the ratio is refused rather than clamped.
        assert_eq!(Resample::for_ratio(9.0).taps(), Resample::MAX_TAPS);
    }
}
