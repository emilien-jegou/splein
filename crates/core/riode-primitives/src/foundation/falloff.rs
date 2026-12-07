// Single responsibility: Non-linear shadow falloff curves with precomputed LUTs.

/// How shadow intensity decreases with distance from the occluder.
///
/// Replaces the CSS "stack N shadows" hack with a single curve: the renderer
/// blurs once, then remaps the blurred coverage through the curve's LUT.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum FalloffCurve {
    /// Uniform coverage (legacy box-blur look).
    Linear,
    /// Crisp contact, dissolves outward (the natural default).
    EaseOut,
    /// Soft contact, tighter far edge.
    EaseIn,
    /// Smoothstep both ends.
    EaseInOut,
    /// Inverse-square-inspired approximation.
    Physical,
    /// Caller-supplied 0..1 -> 0..1 samples, nearest-neighbor.
    Custom(&'static [f32]),
}

impl FalloffCurve {
    /// Discriminant for 9-patch cache keys.
    pub const fn tag(&self) -> u8 {
        match self {
            Self::Linear => 0,
            Self::EaseOut => 1,
            Self::EaseIn => 2,
            Self::EaseInOut => 3,
            Self::Physical => 4,
            Self::Custom(_) => 5,
        }
    }

    /// Shapes normalized coverage 0..1 into 0..1.
    pub fn shape(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseIn => t * t,
            Self::EaseInOut => t * t * (3.0 - 2.0 * t),
            Self::Physical => t.powf(1.4),
            Self::Custom(samples) => {
                if samples.is_empty() {
                    return t;
                }
                let last = samples.len() - 1;
                samples[sample_index(t, last)].clamp(0.0, 1.0)
            }
        }
    }

    /// 256-entry coverage remap table for the rasterizer hot path.
    pub fn lut(&self) -> [u8; 256] {
        let mut out = [0u8; 256];
        for (i, v) in out.iter_mut().enumerate() {
            *v = coverage_byte(self.shape(i as f32 / 255.0));
        }
        out
    }
}

impl Default for FalloffCurve {
    fn default() -> Self {
        Self::EaseOut
    }
}

/// The sample a curve position `t` lands on, out of `last + 1`.
///
/// `t` is a curve position in `0..=1` and the sample list is not: the product is clamped to
/// the sample range before the cast, so a curve asked for a position past its end answers its
/// last sample rather than an index past the array.
fn sample_index(t: f32, last: usize) -> usize {
    if !t.is_finite() || last == 0 {
        return 0;
    }
    let span = last as f32;
    let clamped = (t * span).round().clamp(0.0, span);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=last one line up, so the cast is the rounded sample index"
    )]
    let index = clamped as usize;
    index.min(last)
}

/// A coverage in `0..=1` as the byte a LUT holds.
///
/// Eight bits is the LUT's own resolution: the multiply and the rounding are the conversion,
/// and a value outside the range is the end it runs past.
fn coverage_byte(value: f32) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = (value * 255.0).round().clamp(0.0, 255.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=255 one line up, so the cast is the rounded byte itself"
    )]
    let byte = clamped as u8;
    byte
}
