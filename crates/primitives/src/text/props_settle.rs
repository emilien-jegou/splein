// Single responsibility: Per-text-node desired/displayed ink props.
//
// A text node distinguishes two values for its ink: *desired* (what the
// config says this frame, the builder's answer) and *displayed* (what the
// run actually paints, the transition's answer).
//
// Self-contained by design, the same shape as `settle::TextPlacement`:
// color-in, color-out, no dependency on `anim/` or any notion of "is
// animating" beyond the run's own frames. Change is read off the desired
// value itself, so a retarget mid-flight, a rebuild, or a font swap all
// read correctly without the text domain knowing any of those things exist.
//
// Behavior:
// - First sight of a node: displayed snaps to desired — correct ink on the
//   very first paint, never a fade-in from transparent.
// - Displayed not at target: the run glides a fixed fraction of the
//   remaining distance per frame and snaps exactly on arrival, so a color
//   change reads as a fade. A retarget mid-flight just re-aims the same
//   glide; a rebuild can never strand a half-way hue.
// - Displayed at target: settled. Paint needs no config clone and the idle
//   backstop can sleep.
//
// Scope note: only the run's own ink (`TextConfig::color`) transitions in
// this pass. Size and spacing are shape-time quantities — animating them
// means re-shaping the run every frame, which is a layout epic, not a
// paint stage, and stays out of here.

use riode_core::foundation::Color;

/// Fraction of the remaining distance a gliding run covers per frame.
const GLIDE_RATE: f32 = 0.25;

/// A channel counts as arrived within this distance of its target; one
/// quantum of 8-bit color, under which a fade is indistinguishable from
/// its end.
const ARRIVE_EPSILON: f32 = 1.0 / 255.0;

/// Desired/displayed ink record for one text node. Lives on the node, so it
/// survives reshapes and rebuilds that would reallocate a layout.
#[derive(Clone, Debug, Default)]
pub struct PropSettle {
    displayed: Color,
    live: bool,
}

impl PropSettle {
    /// Observes one frame's desired ink, returning the ink to paint.
    /// `snap_now` is the global snap (the B key), same as for placement.
    pub fn observe(&mut self, desired: Color, snap_now: bool) -> Color {
        if !desired.r.is_finite()
            || !desired.g.is_finite()
            || !desired.b.is_finite()
            || !desired.a.is_finite()
        {
            // A non-finite desired is a caller bug; hold the last good ink.
            return self.displayed;
        }
        if !self.live {
            // First sight: correct ink on the very first paint, never a
            // fade-in from transparent.
            self.displayed = desired;
            self.live = true;
            return self.displayed;
        }
        if snap_now {
            self.displayed = desired;
            return self.displayed;
        }
        if self.displayed != desired {
            self.displayed = glide(self.displayed, desired, GLIDE_RATE, ARRIVE_EPSILON);
        }
        self.displayed
    }

    /// Whether the run paints exactly `desired`. Only settled runs may
    /// replay from the chunk cache; anything else must re-emit so
    /// observation runs on live values.
    pub fn is_settled(&self, desired: Color) -> bool {
        self.live && self.displayed == desired
    }

    /// Whether the run still needs frames to reach `desired`. A pure read,
    /// for the idle backstop.
    pub fn needs_settle(&self, desired: Color) -> bool {
        self.live && !self.is_settled(desired)
    }
}

/// Moves `from` a fraction `rate` of the way toward `target`, snapping
// exactly onto the target once every channel is within `epsilon` — a fade
// must complete, not approach forever.
fn glide(from: Color, target: Color, rate: f32, epsilon: f32) -> Color {
    let near = |a: f32, b: f32| (a - b).abs() < epsilon;
    if near(from.r, target.r)
        && near(from.g, target.g)
        && near(from.b, target.b)
        && near(from.a, target.a)
    {
        return target;
    }
    Color {
        r: from.r + (target.r - from.r) * rate,
        g: from.g + (target.g - from.g) * rate,
        b: from.b + (target.b - from.b) * rate,
        a: from.a + (target.a - from.a) * rate,
    }
}

#[cfg(test)]
mod props_settle_tests {
    use super::*;

    const RED: Color = Color {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    const BLUE: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };

    #[test]
    fn first_sight_snaps_and_is_settled() {
        let mut settle = PropSettle::default();
        let painted = settle.observe(RED, false);
        assert_eq!(painted, RED, "first sight paints the desired ink");
        assert!(settle.is_settled(RED));
        assert!(!settle.needs_settle(RED));
    }

    #[test]
    fn a_change_glides_and_latches_exactly() {
        let mut settle = PropSettle::default();
        settle.observe(RED, false);
        let mut painted = settle.observe(BLUE, false);
        assert_ne!(painted, BLUE, "a change starts a fade, not a snap");
        assert!(settle.needs_settle(BLUE));
        let mut frames = 0;
        while painted != BLUE {
            painted = settle.observe(BLUE, false);
            frames += 1;
            assert!(frames < 100, "the fade never completed");
        }
        assert!(settle.is_settled(BLUE));
        assert!(!settle.needs_settle(BLUE));
    }

    #[test]
    fn a_retarget_mid_fade_re_aims_without_stranding() {
        let mut settle = PropSettle::default();
        settle.observe(RED, false);
        settle.observe(BLUE, false);
        let mut painted = settle.observe(RED, false);
        let mut frames = 0;
        while painted != RED {
            painted = settle.observe(RED, false);
            frames += 1;
            assert!(frames < 100, "the retarget stranded a half-way hue");
        }
        assert_eq!(painted, RED);
    }

    #[test]
    fn the_global_snap_jumps_straight_to_the_target() {
        let mut settle = PropSettle::default();
        settle.observe(RED, false);
        let painted = settle.observe(BLUE, true);
        assert_eq!(painted, BLUE, "the snap skips the fade");
        assert!(settle.is_settled(BLUE));
    }

    #[test]
    fn a_non_finite_desired_holds_the_last_good_ink() {
        let mut settle = PropSettle::default();
        settle.observe(RED, false);
        let bad = Color::rgba().r(f32::NAN).g(0.0).b(0.0).a(1.0).call();
        assert_eq!(settle.observe(bad, false), RED, "hold the last good ink");
        assert!(settle.is_settled(RED));
    }
}
