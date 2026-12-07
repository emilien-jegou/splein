// Responsibility: The two-contact recogniser — turning pointer samples into the
// geometry of a pinch, a two-finger pan and a twist, which are one gesture.

use super::event::{
    GesturePhase, PinchInfo, PointerEvent, PointerId, PointerPhase, SwipeDirection, SwipeInfo,
};
use super::super::foundation::Point;

/// How many contacts own a gesture.
///
/// A third finger cannot change the distance or the angle between the first two,
/// so it is ignored — the rule every platform follows, and the reason `contacts`
/// is reported rather than inferred.
const MAX_CONTACTS: usize = 2;

/// Below this distance, in logical pixels, the contacts are treated as one point
/// and the scale is held at `1.0` rather than exploding on a divide.
const MIN_SPAN: f32 = 1.0;

/// The speed a gesture must be thrown at to count as a swipe, in logical pixels
/// per second.
///
/// A slow drag is a drag: it ends where it was put, and nothing "flicks". The
/// threshold sits above ordinary dragging speed and below a deliberate throw —
/// the same neighbourhood every platform uses, and the reason a swipe is a
/// decision rather than a distance.
pub const SWIPE_SPEED: f32 = 500.0;

/// How far a finger may drift, in logical pixels, and still be a tap.
///
/// A tap is not "a gesture that did nothing": it is the gesture where every contact stayed where it
/// was put. The allowance is the same order as the drag threshold so a finger that travelled far
/// enough to be a drag is never also a tap.
const TAP_SLOP: f32 = 12.0;

/// The shortest throw a swipe can be, in logical pixels.
///
/// Speed alone would call a 2 px jitter a flick on a high-resolution pointer;
/// two thresholds, one on each, is the shape every gesture recogniser settled on.
pub const SWIPE_DISTANCE: f32 = 12.0;

/// Reads a released gesture's speed and travel as a swipe, or `None`.
///
/// The one place the decision is made, so a one-finger flick and a two-finger one
/// cannot disagree: the caller says how fast and how far, this says which way. A
/// diagonal is resolved by the dominant axis, which is the only reading that does
/// not need a fifth name.
pub fn swipe(velocity: Point, distance: f32, contacts: u8) -> Option<SwipeInfo> {
    if !velocity.x.is_finite() || !velocity.y.is_finite() || !distance.is_finite() {
        return None;
    }
    if velocity.x.hypot(velocity.y) < SWIPE_SPEED || distance < SWIPE_DISTANCE {
        return None;
    }
    let direction = if velocity.x.abs() >= velocity.y.abs() {
        if velocity.x < 0.0 {
            SwipeDirection::Left
        } else {
            SwipeDirection::Right
        }
    } else if velocity.y < 0.0 {
        SwipeDirection::Up
    } else {
        SwipeDirection::Down
    };
    Some(SwipeInfo {
        direction,
        distance,
        velocity,
        contacts,
    })
}

/// One finger on the surface.
#[derive(Copy, Clone, Debug)]
struct Contact {
    id: PointerId,
    position: Point,
    /// Where this contact landed, so a tap can be told from a gesture that moved.
    press: Point,
}

/// Recognises the gestures that need more than one contact.
///
/// The tracker above this one (`PointerTracker`) follows *the* pointer: one
/// position, one press, one capture. That is the right model for a mouse and for
/// a single finger, and it is blind by construction to the only thing that makes
/// a pinch a pinch — that there are two points, and that what matters is the
/// distance and the angle *between* them.
///
/// So this is a second, smaller state machine over the same samples: it keeps the
/// live contacts, records the geometry at the moment the second contact lands,
/// and reads every later sample against that origin. `scale` and `rotation` are
/// cumulative since the start (a handler that wants a per-frame delta reads
/// `delta`, which is the centroid's movement) because that is what a zoom wants
/// and what a per-event delta would make every handler re-accumulate.
///
/// Whatever moves the two contacts is one gesture: a **pan** is `scale == 1.0`, a
/// **twist** is `rotation != 0`, a **pinch** is neither. Three readings of the
/// same two points, one event — a separate `on:pan` would be `drag` again with a
/// different finger count.
///
/// Platform deltas are the other source this must accept: macOS reports
/// `TouchpadMagnify`/`TouchpadRotate` as per-event increments with no positions
/// at all, so the geometry here is a contract on [`PinchInfo`], not on how it was
/// measured.
#[derive(Default)]
pub struct GestureTracker {
    /// Live contacts, at most [`MAX_CONTACTS`].
    contacts: Vec<Contact>,
    /// Distance and angle between the contacts when the gesture began.
    origin: Option<(f32, f32)>,
    /// The most recent reading, so the gesture's `Ended` can report where it
    /// finished rather than falling back to the origin.
    last: Option<PinchInfo>,
    /// Where the centroid was when the gesture began, and the recent centroid
    /// samples the release velocity is measured over.
    start: Point,
    trail: [Option<(Point, f32)>; 2],
    /// How far the centroid has travelled, for the swipe decision.
    distance: f32,
    /// Whether a two-contact gesture is in flight.
    active: bool,
    /// How many fingers have landed since the surface was last free, past
    /// [`MAX_CONTACTS`] included.
    ///
    /// A third finger cannot change the geometry of the first two, and it is ignored for that
    /// purpose — but it *can* be the difference between a two-finger tap and a three-finger one, so
    /// it is counted even when it is not read.
    fingers: u8,
    /// Whether any contact has drifted past [`TAP_SLOP`] since it landed.
    moved: bool,
    /// Set when the gesture ended as a tap: how many fingers were down.
    tap: Option<u8>,
}

impl GestureTracker {
    /// A recogniser with no contacts down.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a two-contact gesture is in flight.
    ///
    /// The primary tracker freezes while this is true: two fingers are a gesture,
    /// and neither of them is a click, a drag, or a selection.
    #[inline]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// How many contacts are down, up to [`MAX_CONTACTS`].
    #[inline]
    pub fn contacts(&self) -> u8 {
        u8::try_from(self.contacts.len()).unwrap_or(u8::MAX)
    }

    /// Folds one pointer sample in, answering a reading when the sample changed
    /// the gesture's geometry.
    ///
    /// `None` means "this sample is not the second contact's business": a first
    /// finger (the primary tracker owns it), a third finger (ignored), a move that
    /// belongs to no live contact, or the last contact's release.
    pub fn feed(&mut self, event: &PointerEvent, at: f32) -> Option<PinchInfo> {
        match event.phase {
            PointerPhase::Down => {
                if let Some(contact) = self.contacts.iter_mut().find(|c| c.id == event.id) {
                    contact.position = event.position;
                    return self.sample(GesturePhase::Moved, at);
                }
                // Counted before the geometry gate: the fourth finger is not geometry, it is a
                // finger, and a tap's name depends on it.
                self.fingers = self.fingers.saturating_add(1);
                if self.contacts.len() >= MAX_CONTACTS {
                    return None;
                }
                self.contacts.push(Contact {
                    id: event.id,
                    position: event.position,
                    press: event.position,
                });
                if self.contacts.len() == MAX_CONTACTS {
                    self.origin = Some(self.geometry());
                    self.active = true;
                    self.start = self.centroid();
                    self.trail = [Some((self.start, at)), None];
                    self.distance = 0.0;
                    // The gesture starts at scale 1 and rotation 0 by definition,
                    // so the first reading is a reading of nothing and `delta` is
                    // the centroid's *movement*, not its position.
                    self.last = Some(PinchInfo {
                        position: self.centroid(),
                        scale: 1.0,
                        rotation: 0.0,
                        delta: Point::ZERO,
                        velocity: Point::ZERO,
                        phase: GesturePhase::Started,
                        contacts: self.contacts(),
                    });
                    return self.last;
                }
                None
            }
            PointerPhase::Move | PointerPhase::Drag => {
                let contact = self.contacts.iter_mut().find(|c| c.id == event.id)?;
                contact.position = event.position;
                // Travel from where *this* contact landed, not from the other one: a two-finger pan
                // moves both, and a tap is the gesture neither finger left.
                let drift = (event.position.x - contact.press.x)
                    .hypot(event.position.y - contact.press.y);
                self.moved |= drift > TAP_SLOP;
                self.sample(GesturePhase::Moved, at)
            }
            PointerPhase::Up => {
                let had_two = self.contacts.len() == MAX_CONTACTS;
                self.contacts.retain(|c| c.id != event.id);
                if had_two && self.active {
                    self.active = false;
                    self.origin = None;
                    // Decided here, while the count is still this gesture's: the fingers that just
                    // ended it are the ones a tap is named after.
                    self.tap = (!self.moved).then_some(self.fingers);
                    let mut ended = self.last?;
                    ended.phase = GesturePhase::Ended;
                    ended.delta = Point::ZERO;
                    ended.contacts = self.contacts();
                    return Some(ended);
                }
                if self.contacts.is_empty() {
                    // The surface is free again: the next gesture counts its own fingers.
                    self.fingers = 0;
                    self.moved = false;
                }
                None
            }
        }
    }

    /// The tap the gesture that just ended was, if any: how many fingers.
    ///
    /// Read once, by the tracker that owns the click burst — a tap is a click with a finger count,
    /// not a fourth gesture. `None` when the gesture moved (it was a pinch, a pan or a twist) or when
    /// no gesture has ended since the last call.
    pub fn take_tap(&mut self) -> Option<u8> {
        self.tap.take()
    }

    /// Drops every contact without reporting, for a gesture the platform took
    /// away rather than one the fingers ended.
    ///
    /// Answers the reading the gesture last produced, with `Cancelled` on it, so
    /// the caller can report where the gesture was abandoned. `None` when nothing
    /// was in flight.
    pub fn cancel(&mut self) -> Option<PinchInfo> {
        self.contacts.clear();
        self.origin = None;
        // An abandoned gesture is not a tap, and the next one counts its own fingers.
        self.tap = None;
        self.fingers = 0;
        self.moved = false;
        let was_active = std::mem::replace(&mut self.active, false);
        let mut last = self.last.take()?;
        if !was_active {
            return None;
        }
        last.phase = GesturePhase::Cancelled;
        last.delta = Point::ZERO;
        last.contacts = 0;
        Some(last)
    }

    /// Reads the two contacts against the origin.
    fn sample(&mut self, phase: GesturePhase, at: f32) -> Option<PinchInfo> {
        if self.contacts.len() != MAX_CONTACTS {
            return None;
        }
        let (distance, angle) = self.geometry();
        let (origin_distance, origin_angle) = self.origin?;
        let position = self.centroid();
        let previous = self.last.map(|last| last.position).unwrap_or(position);
        self.trail = [Some((previous, at)), self.trail[0]];
        self.distance = (position.x - self.start.x).hypot(position.y - self.start.y);
        let info = PinchInfo {
            position,
            scale: if origin_distance > MIN_SPAN {
                distance / origin_distance
            } else {
                1.0
            },
            rotation: wrap(angle - origin_angle),
            delta: Point::new(position.x - previous.x, position.y - previous.y),
            velocity: self.velocity(at),
            phase,
            contacts: u8::try_from(self.contacts.len()).unwrap_or(u8::MAX),
        };
        self.last = Some(info);
        Some(info)
    }

    /// The centroid's speed over the recent trail, in pixels per second.
    ///
    /// Two samples 5 ms apart say nothing about intent, and a stop-then-lift must
    /// not fling — the same honesty the primary tracker's velocity has, kept
    /// separate because it measures a different point.
    fn velocity(&self, at: f32) -> Point {
        let Some((newest, newest_at)) = self.trail[0] else {
            return Point::ZERO;
        };
        let Some((oldest, oldest_at)) = self.trail[1] else {
            return Point::ZERO;
        };
        let dt = newest_at - oldest_at;
        if !(0.016..=0.1).contains(&dt) || newest_at < at - 0.1 {
            // Either too short to mean anything, too old to still be moving, or
            // the same sample twice.
            return Point::ZERO;
        }
        Point::new((newest.x - oldest.x) / dt, (newest.y - oldest.y) / dt)
    }

    /// How far the centroid has travelled since the gesture began, in pixels.
    #[inline]
    pub fn distance(&self) -> f32 {
        self.distance
    }

    /// Distance and angle between the two contacts.
    fn geometry(&self) -> (f32, f32) {
        let (a, b) = (self.contacts[0].position, self.contacts[1].position);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        (dx.hypot(dy), dy.atan2(dx))
    }

    /// The midpoint between the two contacts — where a pinch is aimed.
    fn centroid(&self) -> Point {
        let (a, b) = (self.contacts[0].position, self.contacts[1].position);
        Point::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)
    }
}

/// Folds an angle into `(-π, π]`, so a twist past half a turn reports the short
/// way round instead of accumulating a revolution.
fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let mut angle = angle % TAU;
    if angle > PI {
        angle -= TAU;
    } else if angle <= -PI {
        angle += TAU;
    }
    angle
}

#[cfg(test)]
#[path = "gesture_tests.rs"]
mod gesture_tests;
