// Responsibility: The click burst — how many clicks have landed in the current run, when that run
// expires, and the finger count the last tap was made with.

/// Idle time after which a click burst expires, so two slow clicks are two single clicks.
///
/// Wall time, not engine time: the engine clock is clamped and scaled for animation, so after an
/// idle stretch it cannot report the gap that actually passed, and the burst would never expire in
/// an on-demand frame loop — every click past the second would select a paragraph.
pub const CLICK_BURST_SECS: f32 = 0.4;

/// Clicks past this are not a name anyone uses: single, double, triple, then the burst holds.
const MAX_CLICKS: u32 = 3;

/// The run of clicks that lands on one target, and the tap carried across a gesture.
///
/// Two things live here because they are one question: *what does this release mean?* The count is
/// per target and per run — pressing elsewhere or dragging breaks it — and the tap is the same count
/// reached with more than one finger. Its own type so the clock and the carry between "the gesture
/// ended" and "the press ended" are stated once instead of as three fields the tracker had to keep
/// coherent by hand.
#[derive(Default)]
pub struct ClickBurst {
    /// Clicks completed in the current run.
    clicks: u32,
    /// Wall time of the most recent completed click, for expiry.
    last_wall: f32,
    /// The tap the last multi-contact gesture turned out to be: how many fingers.
    ///
    /// Carried rather than recomputed because the two moments are different samples: the gesture is
    /// over when its second finger lifts, the press when its first one does.
    tap: Option<u8>,
}

impl ClickBurst {
    /// A burst that has counted nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clicks completed in the current run (0 on a first press).
    ///
    /// Read on `Down` to latch selection granularity before the release: 0 is a caret press, 1 a
    /// word press, 2+ a paragraph press.
    #[inline]
    pub fn count(&self) -> u32 {
        self.clicks
    }

    /// Drops the run, so the next press counts as a first click.
    #[inline]
    pub fn reset(&mut self) {
        self.clicks = 0;
    }

    /// Forgets the run if it has been idle longer than [`CLICK_BURST_SECS`].
    pub fn expire(&mut self, wall_now: f32) {
        if self.clicks > 0 && wall_now - self.last_wall > CLICK_BURST_SECS {
            self.clicks = 0;
        }
    }

    /// One click landed: its position in the run, from 1.
    pub fn landed(&mut self, wall_now: f32) -> u32 {
        self.clicks = self.clicks.saturating_add(1).min(MAX_CLICKS);
        self.last_wall = wall_now;
        self.clicks
    }

    /// The click a press would land as, before it has landed.
    ///
    /// Read at the press by a box that activates there (`activate="down"`), so the number a handler
    /// sees does not depend on which moment it was asked at: the release that ends the same press
    /// counts this same click, and would report the same run position.
    pub fn pending(&self) -> u32 {
        self.clicks.saturating_add(1).min(MAX_CLICKS)
    }

    /// Remembers the tap a gesture just ended as, or `None` when it moved.
    #[inline]
    pub fn hold_tap(&mut self, fingers: Option<u8>) {
        self.tap = fingers;
    }

    /// Drops the remembered tap: the press moved, so it is no longer a tap.
    #[inline]
    pub fn forget_tap(&mut self) {
        self.tap = None;
    }

    /// Takes the remembered tap, if any — read once, at the press's end.
    #[inline]
    pub fn take_tap(&mut self) -> Option<u8> {
        self.tap.take()
    }
}
