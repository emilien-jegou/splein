// Responsibility: The two-contact recogniser — turning pointer samples into the
// geometry of a pinch, a two-finger pan and a twist, which are one gesture.

use super::event::{GesturePhase, PinchInfo, PointerEvent, PointerId, PointerPhase};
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

/// One finger on the surface.
#[derive(Copy, Clone, Debug)]
struct Contact {
    id: PointerId,
    position: Point,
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
    /// Whether a two-contact gesture is in flight.
    active: bool,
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
        self.contacts.len() as u8
    }

    /// Folds one pointer sample in, answering a reading when the sample changed
    /// the gesture's geometry.
    ///
    /// `None` means "this sample is not the second contact's business": a first
    /// finger (the primary tracker owns it), a third finger (ignored), a move that
    /// belongs to no live contact, or the last contact's release.
    pub fn feed(&mut self, event: &PointerEvent) -> Option<PinchInfo> {
        match event.phase {
            PointerPhase::Down => {
                if let Some(contact) = self.contacts.iter_mut().find(|c| c.id == event.id) {
                    contact.position = event.position;
                    return self.sample(GesturePhase::Moved);
                }
                if self.contacts.len() >= MAX_CONTACTS {
                    return None;
                }
                self.contacts.push(Contact {
                    id: event.id,
                    position: event.position,
                });
                if self.contacts.len() == MAX_CONTACTS {
                    self.origin = Some(self.geometry());
                    self.active = true;
                    // The gesture starts at scale 1 and rotation 0 by definition,
                    // so the first reading is a reading of nothing and `delta` is
                    // the centroid's *movement*, not its position.
                    self.last = Some(PinchInfo {
                        position: self.centroid(),
                        scale: 1.0,
                        rotation: 0.0,
                        delta: Point::ZERO,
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
                self.sample(GesturePhase::Moved)
            }
            PointerPhase::Up => {
                let had_two = self.contacts.len() == MAX_CONTACTS;
                self.contacts.retain(|c| c.id != event.id);
                if had_two && self.active {
                    self.active = false;
                    self.origin = None;
                    let mut ended = self.last?;
                    ended.phase = GesturePhase::Ended;
                    ended.delta = Point::ZERO;
                    ended.contacts = self.contacts();
                    return Some(ended);
                }
                None
            }
        }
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
    fn sample(&mut self, phase: GesturePhase) -> Option<PinchInfo> {
        if self.contacts.len() != MAX_CONTACTS {
            return None;
        }
        let (distance, angle) = self.geometry();
        let (origin_distance, origin_angle) = self.origin?;
        let position = self.centroid();
        let previous = self.last.map(|last| last.position).unwrap_or(position);
        let info = PinchInfo {
            position,
            scale: if origin_distance > MIN_SPAN {
                distance / origin_distance
            } else {
                1.0
            },
            rotation: wrap(angle - origin_angle),
            delta: Point::new(position.x - previous.x, position.y - previous.y),
            phase,
            contacts: self.contacts.len() as u8,
        };
        self.last = Some(info);
        Some(info)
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
