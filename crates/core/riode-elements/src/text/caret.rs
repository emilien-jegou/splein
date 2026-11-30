// Responsibility: The caret's blink contract — its period, its phase, and when it is drawn at all.

//! §13.5 of `ui-ux-roadmap.md` is the contract. Four rules, each one there because the naive version
//! is visibly wrong:
//!
//! - `on = 530 ms`, `off = 530 ms`. Chrome and Firefox hardcode ~500 ms each way; macOS exposes the
//!   period as a user default. Ours is the seam a port would set.
//! - **Reset the phase on every input.** Without this a caret can be in its off phase exactly when the
//!   user types, which reads as a dropped keystroke.
//! - **Never draw it for a range**, and never while paused. Both are the same reason macOS stops its
//!   timer: a blink under a live gesture or over a selection is noise.
//! - **Advance by the observed clock, not by a nominal period.** The phase is a wall-clock fact, so a
//!   stalled frame must not add two blinks at once, and it must not add none either.

use std::cell::Cell;

pub use super::selection::CARET_WIDTH;

/// How a caret blinks.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CaretTheme {
    /// How long the caret is drawn, in seconds.
    pub on: f32,
    /// How long it is hidden, in seconds.
    pub off: f32,
    /// Stroke width, logical px.
    pub width: f32,
}

impl Default for CaretTheme {
    fn default() -> Self {
        Self {
            on: 0.530,
            off: 0.530,
            width: CARET_WIDTH,
        }
    }
}

impl CaretTheme {
    /// The full cycle, floored so a theme of zeros cannot divide by it.
    pub fn period(&self) -> f32 {
        (self.on.max(0.0) + self.off.max(0.0)).max(1e-3)
    }
}

/// One caret's phase. Owned by the run that can paint a caret, so two fields blink independently —
/// which is also why the clock is shared and the origin is not.
#[derive(Clone, Debug, Default)]
pub struct CaretBlink {
    theme: Cell<CaretTheme>,
    /// Seconds into the current cycle, always in `0..period`.
    phase: Cell<f32>,
    /// The clock reading the phase was last advanced to, so a frame is charged its own elapsed time.
    at: Cell<Option<f32>>,
    /// Set while something other than the blink owns the caret: a live drag.
    paused: Cell<bool>,
}

impl CaretBlink {
    /// Restarts the cycle at *visible*. Every keystroke, caret move and pointer press calls this.
    pub fn reset(&self) {
        self.phase.set(0.0);
    }

    /// Stops drawing the caret entirely, without losing the phase.
    pub fn set_paused(&self, paused: bool) {
        self.paused.set(paused);
    }

    pub fn set_theme(&self, theme: CaretTheme) {
        if self.theme.get() != theme {
            self.theme.set(theme);
        }
    }

    /// Advances to `now` and says whether the caret should be drawn this frame.
    ///
    /// The delta is measured from the previous reading rather than from an origin, so a process that
    /// has been up for hours still resolves a half-second blink: `f32` cannot hold a period that fine
    /// once the elapsed time is large, but a per-frame delta is always small.
    pub fn visible_at(&self, now: f32) -> bool {
        let last = self.at.replace(Some(now)).unwrap_or(now);
        let step = (now - last).max(0.0);
        let theme = self.theme.get();
        let period = theme.period();
        let phase = (self.phase.get() + step).rem_euclid(period);
        self.phase.set(phase);
        !self.paused.get() && phase < theme.on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phase rides the clock it is given: half a period of "on", half of "off", repeated.
    #[test]
    fn the_caret_is_visible_for_the_whole_on_half() {
        let blink = CaretBlink::default();
        blink.set_theme(CaretTheme::default());
        let mut now = 100.0;
        blink.visible_at(now);
        // 259 ms in: still on (on = 530 ms).
        now += 0.259;
        assert!(blink.visible_at(now));
        // 530 ms exactly: the half-open interval ends here, so it is off.
        now += 0.271;
        assert!(!blink.visible_at(now));
        // 1060 ms: one full cycle later, on again.
        now += 0.530;
        assert!(blink.visible_at(now));
    }

    /// A reset puts the caret back on *now*, so the frame a keystroke lands on always shows it.
    #[test]
    fn an_input_restarts_the_cycle_at_visible() {
        let blink = CaretBlink::default();
        let mut now = 0.0;
        blink.visible_at(now);
        now += 0.9; // deep in the off half
        assert!(!blink.visible_at(now));
        blink.reset();
        assert!(blink.visible_at(now), "the keystroke's own frame is blank");
        now += 0.1;
        assert!(blink.visible_at(now));
    }

    /// A stalled frame advances the phase by the real elapsed time, wrapped — never by a nominal tick,
    /// which would jump the caret several half-cycles.
    #[test]
    fn a_long_gap_wraps_instead_of_drifting() {
        let blink = CaretBlink::default();
        blink.set_theme(CaretTheme::default());
        blink.visible_at(0.0);
        // 2.65 s is exactly two and a half cycles: back to the start of the off half.
        assert!(!blink.visible_at(2.65));
        assert!(blink.visible_at(3.18), "3.18 s is three whole cycles");
    }

    /// A paused caret is not drawn, whatever its phase.
    #[test]
    fn a_paused_caret_is_never_drawn() {
        let blink = CaretBlink::default();
        blink.set_paused(true);
        assert!(!blink.visible_at(0.0));
        blink.reset();
        assert!(!blink.visible_at(0.001));
        blink.set_paused(false);
        assert!(blink.visible_at(0.002));
    }

    /// A theme of zeros must not divide by zero or hang the phase at NaN.
    #[test]
    fn a_degenerate_theme_is_total() {
        let blink = CaretBlink::default();
        blink.set_theme(CaretTheme {
            on: 0.0,
            off: 0.0,
            width: 0.0,
        });
        assert!(!blink.visible_at(0.0));
        assert!(!blink.visible_at(1.0));
        assert!(blink.theme.get().period() > 0.0);
    }
}
