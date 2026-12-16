// Single responsibility: Pointer gesture state: capture, drag recognition, and release velocity.

use crate::foundation::Point;
use crate::input::click_burst::ClickBurst;
use crate::input::event::{
    DragInfo, GesturePhase, PinchInfo, PointerButton, PointerEvent, PointerPhase, TrackerChange,
};
use crate::input::gesture::GestureTracker;
use crate::tree::NodeId;

/// Pointer travel, in logical pixels, before a press becomes a drag rather than a click.
pub const DRAG_THRESHOLD: f32 = 4.0;

/// How much of the recent pointer history release velocity is averaged over.
///
/// A hundred milliseconds is the window `UIPanGestureRecognizer` and every browser use: a short one
/// tracks jitter instead of a flick, a long one drags in the throwaway velocity of the moment the
/// pointer stopped, which is not what the user meant.
const VELOCITY_WINDOW_SECS: f32 = 0.1;

/// The shortest span a release velocity is measured over.
///
/// Two samples 5 ms apart say nothing about intent — a click can deliver that — so a span under this
/// reports zero, and a click becomes a click rather than a tiny fling.
const MIN_SPAN_SECS: f32 = 0.016;

/// How long a press must be held, without moving past [`DRAG_THRESHOLD`], before
/// it is a long press.
///
/// Half a second is the number every desktop settled on: shorter and a deliberate
/// press-and-hold-to-select fires while the user is still aiming, longer and the
/// gesture feels broken on a slow machine.
pub const LONG_PRESS_SECS: f32 = 0.5;

/// One sample of pointer history used to reconstruct release velocity.
#[derive(Copy, Clone, Debug)]
struct Sample {
    position: Point,
    at: f32,
}

/// A pointer sample plus the gesture state it implies.
pub struct PointerTracker {
    /// Latest known cursor position, absent while the pointer is outside the window.
    pub cursor: Option<Point>,
    /// Whether a button is currently held.
    held: bool,
    /// Node that received the press, which keeps receiving moves and the release.
    ///
    /// Capture is what makes a drag survive the pointer leaving the view it started on.
    capture: Option<NodeId>,
    /// Position where the press began.
    press_at: Point,
    /// Position of the most recent sample.
    last: Point,
    /// Whether the current press may become a drag at all.
    ///
    /// Set per press by the router from the press chain: a press on content with no
    /// drag handlers is a press no matter how far it moves — the web draws the same
    /// line (a `dragstart` only exists for draggable content), and without it every
    /// click that drifts past the threshold dies silently with no handler observing
    /// anything. Defaults to true so a bare tracker behaves as before.
    drag_enabled: bool,
    /// Whether the gesture has passed the drag threshold.
    dragging: bool,
    /// Whether a click should be delivered when the press is released.
    ///
    /// Cleared when the drag threshold is crossed, so a drag never also fires a click.
    click_armed: bool,
    /// The run of clicks on this target, and the tap a gesture carried into it.
    burst: ClickBurst,
    /// Button that owns the current press/drag sequence.
    button: Option<PointerButton>,
    history: Vec<Sample>,
    /// The two-contact recogniser. It reads the same samples and answers the
    /// gestures a single pointer cannot be: a pinch, a two-finger pan, a twist.
    gestures: GestureTracker,
}

impl PointerTracker {
    /// Creates a tracker with no pointer contact.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the current press may be recognised as a drag.
    ///
    /// The router sets this per press from the press chain. Test and harness code
    /// driving the tracker directly keeps the default (enabled).
    pub fn set_drag_enabled(&mut self, enabled: bool) {
        self.drag_enabled = enabled;
    }

    /// Node currently capturing the gesture.
    #[inline]
    pub fn capture(&self) -> Option<NodeId> {
        self.capture
    }

    /// Whether a gesture is in progress, past or short of the drag threshold.
    #[inline]
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Whether the gesture has been recognised as a drag.
    #[inline]
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Clicks completed in the current burst (0 on a first press).
    ///
    /// The router reads this on `Down` to latch selection granularity before
    /// the release: 0 is a caret press, 1 a word press, 2+ a paragraph press.
    #[inline]
    pub fn burst_count(&self) -> u32 {
        self.burst.count()
    }

    /// The click the live press would land as, before it lands.
    ///
    /// The count a release will report for the press in flight, so a box that activates at the
    /// press (`activate="down"`) hands its handler the same run position a release-time click
    /// would have. Meaningless when no press is held; the router only reads it on one.
    #[inline]
    pub fn pending_click(&self) -> u32 {
        self.burst.pending()
    }

    /// Drops the current burst, so the next press counts as a first click.
    ///
    /// The router calls this when a press lands on a different target than
    /// the previous one: multi-click counts are per target (a button press
    /// must not turn the next press into a word select), and the timeout
    /// alone cannot tell targets apart.
    #[inline]
    pub fn reset_burst(&mut self) {
        self.burst.reset();
    }

    /// Whether releasing now would deliver a click.
    #[inline]
    pub fn click_armed(&self) -> bool {
        self.click_armed
    }

    /// Pointer velocity over the recent history, in logical pixels per second.
    ///
    /// Computed from engine-supplied timestamps rather than the wall clock so a headless test
    /// stepping fixed deltas measures the same velocity the app would.
    pub fn velocity(&self) -> Point {
        if self.history.len() < 2 {
            return Point::ZERO;
        }
        let newest = *self.history.last().expect("checked length");
        // The *oldest* sample still inside the window, which is the whole span the flick
        // covers. Falling back to the oldest available keeps a single slow drag from
        // reporting zero velocity.
        let oldest = self
            .history
            .iter()
            .find(|s| newest.at - s.at <= VELOCITY_WINDOW_SECS)
            .copied()
            .unwrap_or_else(|| *self.history.first().expect("checked length"));
        let dt = newest.at - oldest.at;
        // Under MIN_SPAN there is no flick to measure, and over the window the pointer was still for
        // longer than the window itself — a pause-then-lift must not fling, or the UI misread the user.
        if !(MIN_SPAN_SECS..=VELOCITY_WINDOW_SECS).contains(&dt) {
            return Point::ZERO;
        }
        Point::new(
            (newest.position.x - oldest.position.x) / dt,
            (newest.position.y - oldest.position.y) / dt,
        )
    }

    /// Current drag payload, for handing to a gesture callback.
    pub fn drag_info(&self, position: Point, held: bool) -> DragInfo {
        DragInfo {
            position,
            delta: Point::new(position.x - self.press_at.x, position.y - self.press_at.y),
            velocity: self.velocity(),
            held,
        }
    }

    /// Folds one pointer sample into the tracker at engine time `at` and wall
    /// time `wall_now`, returning what changed.
    ///
    /// Engine time drives velocity; wall time expires the click burst. They
    /// differ whenever frames run on demand: engine time clamps idle gaps for
    /// animation stability, wall time reports them in full.
    pub fn feed(&mut self, event: &PointerEvent, at: f32, wall_now: f32) -> TrackerChange {
        // The recogniser reads the sample before the primary machine can: a
        // second contact turns two fingers into a gesture, and a gesture is
        // neither a click nor a drag. Everything about the primary state — the
        // press, the capture, the burst — survives the gesture and is disarmed
        // while it lasts.
        if let Some(info) = self.gestures.feed(event, at) {
            self.hold_for_gesture();
            // A gesture that stayed put is not a pinch, it is a tap with two fingers —
            // the reading a trackpad user expects to be a secondary click, and the
            // same event macOS calls smart zoom once it repeats.
            if info.phase == GesturePhase::Ended {
                self.burst.hold_tap(self.gestures.take_tap());
            }
            return TrackerChange::Pinched(info);
        }
        if self.gestures.is_active() {
            // A live gesture owns every sample until it ends, including the ones
            // it does not read (a third finger, a hover between samples). Nothing
            // to dispatch, and nothing for the primary machine to see either.
            return TrackerChange::GestureHeld;
        }
        match event.phase {
            PointerPhase::Down if self.button.is_some() => return TrackerChange::Moved,
            PointerPhase::Up if self.button != Some(event.button) => return TrackerChange::Moved,
            _ => {}
        }
        // A burst expires on its own so a slow second click is a fresh single click.
        self.burst.expire(wall_now);
        self.cursor = Some(event.position);
        self.push_sample(event.position, at);

        match event.phase {
            PointerPhase::Down => {
                self.button = Some(event.button);
                self.held = true;
                self.dragging = false;
                self.click_armed = event.button == PointerButton::Primary;
                self.press_at = event.position;
                self.last = event.position;
                self.history.clear();
                self.push_sample(event.position, at);
                TrackerChange::Pressed
            }
            PointerPhase::Move | PointerPhase::Drag => {
                // The threshold is checked in both phases. A platform can report a held
                // button as a drag-bearing sample without ever delivering a plain move, and
                // a gesture must still be recognised when the finger simply leaves the view.
                if self.held {
                    let travel = (event.position.x - self.press_at.x)
                        .hypot(event.position.y - self.press_at.y);
                    // Gated on drag interest as well as distance: a press on content
                    // with no drag handlers never becomes a drag, however far it moves.
                    // Without this, every click that drifts past the threshold dies —
                    // no click, and no drag handler observing anything either.
                    // Gated on drag interest as well as distance: a press on content
                    // with no drag handlers never becomes a drag, however far it moves.
                    if self.drag_enabled && !self.dragging && travel > DRAG_THRESHOLD {
                        self.dragging = true;
                        // Movement disqualifies the press as a click, so releasing after a
                        // drag cannot also fire one.
                        self.click_armed = false;
                        // A drag also breaks the click burst: the press never
                        // completed as a click, so the next press must start
                        // fresh instead of inheriting a stale double-click
                        // count and selecting a word or a paragraph.
                        self.burst.reset();
                        self.last = event.position;
                        return TrackerChange::DragStarted;
                    }
                    // A press that travels is no longer the tap the gesture carried: a
                    // click on release would fire at the end of a two-finger drag.
                    if travel > DRAG_THRESHOLD {
                        self.burst.forget_tap();
                    }
                }
                self.last = event.position;
                // A drag-phase sample below the threshold is not a drag step: some
                // platforms report any held movement as drag-bearing, and treating a
                // 1px wiggle as a drag would both move the view and (via click_armed
                // still holding) deliver a click for the same press. Only a recognised
                // drag streams steps; anything else is an ordinary move.
                if event.phase == PointerPhase::Drag && self.dragging {
                    TrackerChange::Dragged
                } else {
                    TrackerChange::Moved
                }
            }
            PointerPhase::Up => {
                self.held = false;
                self.button = None;
                let was_dragging = self.dragging;
                self.dragging = false;
                self.capture = None;
                self.last = event.position;
                if self.click_armed {
                    self.click_armed = false;
                    return TrackerChange::Released {
                        click: self.burst.landed(wall_now),
                        contacts: 1,
                    };
                }
                // The press is over and it was a tap with more than one finger: the same
                // event as a click, counted from the same burst, named by how many fingers
                // made it. `click_armed` is false here — a gesture disarms it — which is
                // exactly why the tap is carried across that gap.
                if let Some(contacts) = self.burst.take_tap() {
                    return TrackerChange::Released {
                        click: self.burst.landed(wall_now),
                        contacts,
                    };
                }
                if was_dragging {
                    TrackerChange::DragEnded
                } else {
                    TrackerChange::Released {
                        click: 0,
                        contacts: 1,
                    }
                }
            }
        }
    }

    /// How far the gesture's centroid has travelled, in window pixels — the
    /// distance half of the swipe decision.
    ///
    /// Read at the gesture's end, when the reading that closed it is dispatched.
    #[inline]
    pub fn gesture_distance(&self) -> f32 {
        self.gestures.distance()
    }

    /// Disarms the primary gesture because two fingers replaced it.
    ///
    /// A pinch must not also produce a click, and the finger that is left when the
    /// other lifts must not drag: the press is already spoken for. `drag_enabled`
    /// is restored by the router on the next press, so this only lasts as long as
    /// the gesture does.
    fn hold_for_gesture(&mut self) {
        self.click_armed = false;
        self.dragging = false;
        self.drag_enabled = false;
        self.history.clear();
    }

    /// Appends a sample, discarding history older than the velocity window.
    fn push_sample(&mut self, position: Point, at: f32) {
        self.history.push(Sample { position, at });
        if self.history.len() > 2 {
            let cutoff = at - VELOCITY_WINDOW_SECS;
            let drop = self
                .history
                .iter()
                .position(|s| s.at >= cutoff)
                .unwrap_or(self.history.len() - 1);
            if drop > 0 {
                self.history.drain(..drop);
            }
        }
    }

    /// Assigns the node that captured the press.
    #[inline]
    pub fn set_capture(&mut self, node: Option<NodeId>) {
        self.capture = node;
    }
}

impl Default for PointerTracker {
    fn default() -> Self {
        Self {
            cursor: None,
            held: false,
            capture: None,
            press_at: Point::ZERO,
            last: Point::ZERO,
            drag_enabled: true,
            dragging: false,
            click_armed: false,
            burst: ClickBurst::new(),
            button: None,
            history: Vec::new(),
            gestures: GestureTracker::new(),
        }
    }
}

#[cfg(test)]
#[path = "tracker_tests.rs"]
mod tracker_tests;

impl PointerTracker {
    /// Abandons the gesture in progress, leaving no pointer contact behind.
    ///
    /// Needed when the pointer goes away without a release arriving: the window losing focus,
    /// the cursor leaving the surface, a compositor grabbing the pointer. Dropping only the
    /// hover is not enough, because the capture and the drag flag survive it and the pressed
    /// view stays pinned to a position the pointer abandoned — a row that follows the cursor
    /// off the window and never comes back.
    ///
    /// The click burst is deliberately kept: a press that was abandoned should still not
    /// deliver a click, but a genuine double click on either side of a focus change is still a
    /// double click.
    pub fn cancel_gesture(&mut self) -> Option<PinchInfo> {
        let cancelled = self.gestures.cancel();
        self.held = false;
        self.drag_enabled = true;
        self.dragging = false;
        self.capture = None;
        self.click_armed = false;
        self.button = None;
        self.history.clear();
        self.cursor = None;
        cancelled
    }

    /// Press position, which a gesture measures its drag from.
    #[inline]
    pub fn press_origin(&self) -> Point {
        self.press_at
    }

    /// Button the current gesture concerns.
    #[inline]
    pub fn button(&self) -> PointerButton {
        self.button.unwrap_or(PointerButton::Primary)
    }
}

