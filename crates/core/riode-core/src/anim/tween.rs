// Single responsibility: Duration-bounded interpolation between two values under an easing curve.

use crate::anim::ease::Ease;

/// Tolerance applied when deciding a tween has run its course, relative to its duration.
///
/// Time reaches a tween as a sum of fixed quanta, so `elapsed` lands a few float ulps either
/// side of `duration` rather than exactly on it. Comparing with `>=` alone therefore leaves a
/// tween that has visibly finished reporting itself unfinished, which keeps the engine awake
/// looking for motion that will never arrive — the animation stops and the frame loop does
/// not. The tolerance is far below one animation step, so it can only absorb arithmetic noise.
fn completion_tolerance(duration: f32) -> f32 {
    (duration * 1e-4).clamp(1e-6, crate::anim::clock::FIXED_STEP_SECS * 0.5)
}

/// Duration-bounded interpolation between two values under an easing curve.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Tween {
    /// Total duration in seconds.
    pub duration: f32,
    /// Easing curve applied to normalized elapsed time.
    pub ease: Ease,
}

impl Tween {
    /// Creates a tween lasting `duration` seconds under the given curve.
    pub const fn new(duration: f32, ease: Ease) -> Self {
        Self { duration, ease }
    }

    /// Linear fraction of the tween elapsed, clamped to 0..=1.
    pub fn fraction(&self, elapsed: f32) -> f32 {
        if !elapsed.is_finite() || !self.duration.is_finite() {
            return 0.0;
        }
        if self.duration > 0.0 {
            (elapsed / self.duration).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// Eased progress for `elapsed` seconds.
    pub fn progress(&self, elapsed: f32) -> f32 {
        self.ease.sample(self.fraction(elapsed))
    }

    /// Whether `elapsed` seconds has reached the full duration, within arithmetic tolerance.
    pub fn is_complete(&self, elapsed: f32) -> bool {
        !elapsed.is_finite()
            || !self.duration.is_finite()
            || elapsed >= self.duration - completion_tolerance(self.duration)
    }

    /// Interpolates between `from` and `to` at `elapsed` seconds.
    pub fn lerp(&self, elapsed: f32, from: f32, to: f32) -> f32 {
        from + (to - from) * self.progress(elapsed)
    }
}

/// Duration sugar so animation call sites can read like `300.ms()`.
pub trait Millis {
    /// Converts a millisecond count into seconds.
    fn ms(self) -> f32;
}

impl Millis for f32 {
    /// Converts a fractional millisecond count into seconds.
    fn ms(self) -> f32 {
        self / 1000.0
    }
}

impl Millis for u32 {
    /// Converts a whole millisecond count into seconds.
    fn ms(self) -> f32 {
        self as f32 / 1000.0
    }
}
