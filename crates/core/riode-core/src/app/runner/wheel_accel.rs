// Responsibility: Apple's wheel acceleration — how much one notch is worth, as a function of how
// fast the notches are arriving.

//! A mouse wheel reports one notch at a time and says nothing about how hard it was spun, so a
//! platform that hands us raw notches makes a flick and a nudge the same gesture. macOS does not:
//! AppKit multiplies `scrollingDeltaY` by a gain that rises with the rate of the roll, which is why
//! one flick of a Mac wheel crosses a long page and one nudge moves a few lines.
//!
//! This is that curve, as a value with one state and no clock of its own: [`WheelAccel::gain`] takes
//! the gap since the previous notch, so the whole thing is a pure function of a rate and a unit test
//! needs no sleeping.
//!
//! What it is *not* is smoothing. A gain decides how far a notch reaches; how long the content takes
//! to arrive is `ScrollMotion`'s business (`riode-primitives/src/scroll/motion.rs`), and the two are
//! deliberately separate — a wheel can be accelerated without being animated, and animated without
//! being accelerated.

/// Gap between notches at or above which a roll is slow and a notch is worth exactly itself.
///
/// 180 ms is 5.5 notches a second: the rate of a deliberate roll to the next paragraph. Below it the
/// gain rises, and above it the curve is flat at 1.0 rather than dipping — a wheel that scrolls
/// *less* than a notch when turned slowly would be a different platform's bug.
pub const SLOW_GAP: f32 = 0.18;

/// Most one notch can be worth, as a multiple of itself.
///
/// Saturating is the honest shape: past a point a faster flick is not a longer jump, it is the same
/// jump applied to content that is already blurred. Apple's own curve saturates too; the number is a
/// judgement, and it is the one constant in this file that a test cannot derive.
pub const MAX_GAIN: f32 = 8.0;

/// How fast the estimate relaxes when the roll slows down. A flick has to be read in the two or
/// three notches it lasts, so the estimate takes a *faster* gap immediately and only eases back
/// towards a slower one — the asymmetry is what makes the curve answer a flick at all, and what
/// keeps a hand easing off the wheel from dropping back to a crawl between two notches.
const DECAY: f32 = 0.35;

/// How a wheel's rate turns into how far its notches reach.
///
/// Held across events by whoever reads the platform's wheel events, and reset when a gesture starts.
#[derive(Clone, Copy, Debug)]
pub struct WheelAccel {
    /// The rate the roll is currently running at, in seconds between notches.
    gap: f32,
}

impl Default for WheelAccel {
    fn default() -> Self {
        Self::new()
    }
}

impl WheelAccel {
    /// Idle: the first notch of the next gesture is worth exactly itself.
    pub fn new() -> Self {
        Self { gap: SLOW_GAP }
    }

    /// Forgets the roll. A precise (trackpad) gesture is not a wheel and must not leave its rate
    /// behind for the next wheel event to inherit.
    pub fn reset(&mut self) {
        self.gap = SLOW_GAP;
    }

    /// The multiplier for one notch, given the gap since the previous one.
    ///
    /// `None` means there is no previous notch — the first of a gesture, or one that arrived after a
    /// pause — and answers 1.0: a roll has to establish a rate before it can be taken for a flick, or
    /// the first notch of every slow roll would jump.
    pub fn gain(&mut self, gap: Option<f32>) -> f32 {
        match gap {
            Some(gap) if gap.is_finite() && gap > 0.0 && gap < SLOW_GAP => {
                // Rise at once, relax slowly: see `DECAY`.
                self.gap = if gap < self.gap {
                    gap
                } else {
                    self.gap + (gap - self.gap) * DECAY
                };
                (SLOW_GAP / self.gap).clamp(1.0, MAX_GAIN)
            }
            // Slow, or no predecessor: the rate is the slow one, and the answer is one notch.
            _ => {
                self.reset();
                1.0
            }
        }
    }
}

#[cfg(test)]
#[path = "wheel_accel_tests.rs"]
mod wheel_accel_tests;
