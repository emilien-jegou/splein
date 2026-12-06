// Responsibility: Landing a timeline's playhead on a declared label — the
// quarter second of travel a stopped wheel is owed, and the labels it lands on.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::imports::*;
use super::spring::Spring;
use super::timeline::TimelineHandle;
use super::track::ScalarTrack;

/// Spring whose critically damped settle time is roughly `seconds`.
///
/// A critically damped spring decays as `e^{-omega t}` and is visually settled
/// at 4 time constants, so `omega = 4 / seconds`. The same curve a smooth scrub
/// uses, so a released wheel and a scrubbed scroll feel like one motion.
pub(super) fn spring_with_settle(seconds: f32) -> Spring {
    let omega = 4.0 / seconds;
    Spring::new(omega * omega, 2.0 * omega, 1.0)
}

/// The label fraction nearest `progress`, or `None` when nothing is labelled.
pub(super) fn nearest_label(labels: &[(String, f32)], progress: f32) -> Option<f32> {
    labels
        .iter()
        .map(|(_, fraction)| *fraction)
        .min_by(|a, b| (a - progress).abs().total_cmp(&(b - progress).abs()))
}

/// Everything a landing keeps between release and rest: the declared beats, the
/// travel in flight, and whether a travel is already running.
pub(super) struct SnapState {
    /// Label fractions in `0.0..=1.0`, in declaration order.
    pub(super) labels: Vec<(String, f32)>,
    /// The travel in flight. `None` before the first snap, retargeted in place
    /// afterwards so a second stop mid-glide bends the curve and keeps the
    /// velocity the playhead already had.
    track: RefCell<Option<ScalarTrack>>,
    running: Cell<bool>,
}

impl SnapState {
    pub(super) fn new(labels: Vec<(String, f32)>) -> Self {
        Self {
            labels,
            track: RefCell::new(None),
            running: Cell::new(false),
        }
    }
}

/// Advances a landing, seeking the playhead each frame and retiring on rest.
struct SnapTicker {
    handle: TimelineHandle,
    snap: Rc<SnapState>,
}

impl Ticker for SnapTicker {
    fn advance(&mut self, dt: f32) -> bool {
        let (position, settled) = {
            let mut slot = self.snap.track.borrow_mut();
            let Some(track) = slot.as_mut() else {
                return false;
            };
            track.advance(dt);
            if track.is_settled() {
                // Land exactly: a residue would leave the playhead a hair off
                // the beat it was told to reach.
                (track.target, true)
            } else {
                (track.position, false)
            }
        };
        self.handle.seek(position);
        if settled {
            self.snap.running.set(false);
        }
        !settled
    }
}

impl TimelineHandle {
    /// The declared beats, as fractions of the total, in declaration order.
    ///
    /// The builder records labels in seconds, where the next entry would start;
    /// a playhead is a fraction of the total, so this is the recorded list
    /// divided by that total — the one place the two units meet.
    pub fn labels(&self) -> Vec<(String, f32)> {
        self.snap.labels.clone()
    }

    /// Glides the playhead onto the declared label nearest where it is now.
    ///
    /// This is what a stopped wheel is owed: the app hears `GesturePhase::Ended`
    /// in its own handler and says which beat to land on, and the engine spends
    /// `seconds` travelling there. The nearest label is read at *release*, so a
    /// hard throw still lands on a beat instead of between two. A travel already
    /// in flight is retargeted in place rather than restarted. `seconds` of zero
    /// or less — or a non-finite span — jumps.
    ///
    /// It pauses the timeline's own playback first: a snap owns the cursor, and
    /// two clocks writing one playhead is the one thing that cannot be allowed.
    pub fn snap_to_nearest_label(&self, seconds: f32) {
        let progress = self.progress();
        if let Some(target) = nearest_label(&self.snap.labels, progress) {
            self.travel_to(target, seconds);
        }
    }

    /// Glides the playhead onto the label named `name`, over `seconds`.
    ///
    /// Returns `false` when this timeline declares no such label, and then
    /// nothing moves — a typo at a call site is a silent non-event rather than a
    /// jump to zero.
    pub fn snap_to_label(&self, name: &str, seconds: f32) -> bool {
        let target = self
            .snap
            .labels
            .iter()
            .find(|(label, _)| label == name)
            .map(|(_, fraction)| *fraction);
        match target {
            Some(target) => {
                self.travel_to(target, seconds);
                true
            }
            None => false,
        }
    }

    /// The body both snap doors share: one travel, from wherever the playhead
    /// is to one label fraction.
    fn travel_to(&self, target: f32, seconds: f32) {
        self.pause();
        let from = self.progress();
        if !seconds.is_finite() || seconds <= 0.0 || (target - from).abs() <= f32::EPSILON {
            self.seek(target);
            return;
        }
        let spring = spring_with_settle(seconds);
        {
            let mut slot = self.snap.track.borrow_mut();
            match slot.as_mut() {
                Some(track) => {
                    // A second stop may ask for a different hurry; the position
                    // and velocity it already has are what must not be lost.
                    track.spring = spring;
                    track.retarget(target);
                }
                None => *slot = Some(ScalarTrack::new(spring, from, target)),
            }
        }
        if !self.snap.running.get() {
            self.snap.running.set(true);
            self.runtime.borrow_mut().register_ticker(Box::new(SnapTicker {
                handle: self.clone(),
                snap: Rc::clone(&self.snap),
            }));
        }
    }
}
