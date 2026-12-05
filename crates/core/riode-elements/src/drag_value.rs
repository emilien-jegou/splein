// Responsibility: The drag-value behavior — 1:1 drag on one axis, then a
// velocity-carrying release into the transition follower (inertia) with
// optional snap points.
//
// The composed primitive the drag demos hand-rolled: a signal the caller
// reads for props, dragged 1:1 with the pointer and released through a
// transition. The pieces:
//
// - During the drag the raw target and the follower output are written
//   together, so the value tracks the pointer exactly and the follower
//   stays settled — one writer per frame, no fighting.
// - On release the end step writes the release target and the gesture
//   velocity in one `set_with_velocity`. The transition follower consumes
//   that hand-off on its next retarget (single-shot, see
//   `anim::transition`), so a spring coasts from wherever the pointer left
//   off. Writing the hand-off at the end rather than on every step is what
//   keeps it from being consumed by an intermediate retarget.
// - With snap points, the release target is the nearest one — the glide
//   lands on the lattice; without, the target is the velocity projection
//   (`position + velocity * COAST`), an exponential-decay approximation of
//   the same coasting feel, clamped to bounds.
//
// Bounds clamp during the drag; rubber-band elasticity is not modeled here.

use crate::group::handlers::Behavior;
use crate::group::GroupElement;
use riode_core::anim::Transition;
use riode_core::foundation::Point;
use riode_core::input::DragInfo;
use riode_core::reactive::{use_signal, use_transition, Signal};
use std::cell::RefCell;
use std::rc::Rc;

/// The drag axis.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DragAxis {
    X,
    Y,
}

/// How far a release coasts, in seconds of projected velocity. An
/// exponential decay with this time constant covers about the distance a
/// gesture's momentum should carry.
const COAST: f32 = 0.25;

fn axis_of(axis: DragAxis, p: Point) -> f32 {
    match axis {
        DragAxis::X => p.x,
        DragAxis::Y => p.y,
    }
}

/// The release target: nearest snap point, else the velocity projection,
/// always clamped to the bounds.
fn release_target(
    here: f32,
    velocity: f32,
    snap: &[f32],
    bounds: Option<(f32, f32)>,
) -> f32 {
    let target = if snap.is_empty() {
        here + velocity * COAST
    } else {
        *snap
            .iter()
            .min_by(|a, b| (*a - here).abs().total_cmp(&(*b - here).abs()))
            .expect("snap checked non-empty")
    };
    match bounds {
        Some((lo, hi)) => clamp(target, lo, hi),
        None => target,
    }
}

/// `value` held inside `lo..=hi`, tolerating the two ways a caller's bounds go bad.
///
/// `f32::clamp` asserts `min <= max`, so a range built from live data before it is
/// known — a scrubber with `Some((duration, 0.0))` while the duration loads, a page
/// range assembled `(last, first)` — panics mid-drag and takes the frame with it.
/// Inverted bounds are ordered here, and a non-finite bound is ignored.
fn clamp(value: f32, lo: f32, hi: f32) -> f32 {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if !lo.is_finite() || !hi.is_finite() || !value.is_finite() {
        return value;
    }
    value.clamp(lo, hi)
}

/// A draggable one-axis value with release inertia and snap points.
/// `value` is the transitioned signal — read it for props; `raw` is the
/// gesture's target and not for display.
pub struct DragValue {
    /// The raw drag target (what the gesture writes).
    pub raw: Signal<f32>,
    /// The transitioned value — read this for props.
    pub value: Signal<f32>,
    axis: DragAxis,
    snap: Rc<Vec<f32>>,
    bounds: Option<(f32, f32)>,
    momentum: bool,
}

/// Builds a drag-value behavior, recalled across rebuilds inside a hook
/// scope. `snap` are the points (in value coordinates) a release glides to;
/// `momentum` decides whether a release coasts or stops where the pointer
/// left it.
pub fn use_drag_value(
    transition: Transition,
    axis: DragAxis,
    snap: Vec<f32>,
    bounds: Option<(f32, f32)>,
    momentum: bool,
) -> DragValue {
    let raw = use_signal(0.0);
    let value = use_transition(transition, raw);
    DragValue {
        raw,
        value,
        axis,
        snap: Rc::new(snap),
        bounds,
        momentum,
    }
}

impl Behavior for DragValue {
    fn attach(self, row: GroupElement) -> GroupElement {
        let axis = self.axis;
        let raw = self.raw;
        let value = self.value;
        let snap = self.snap.clone();
        let bounds = self.bounds;
        let momentum = self.momentum;

        // Grab memory lives across the two callbacks; the start records it.
        let grab_cell = Rc::new(RefCell::new((0.0_f32, 0.0_f32)));
        let drag_start = {
            let grab_cell = Rc::clone(&grab_cell);
            move |info: &DragInfo| {
                *grab_cell.borrow_mut() = (axis_of(axis, info.position), value.get());
            }
        };
        let drag_step = {
            move |info: &DragInfo| {
                let (pointer, base) = *grab_cell.borrow();
                let v = base + (axis_of(axis, info.position) - pointer);
                let v = match bounds {
                    Some((lo, hi)) => clamp(v, lo, hi),
                    None => v,
                };
                raw.set(v);
                value.set(v);
            }
        };
        let drag_end = move |info: &DragInfo| {
                let velocity = if momentum { axis_of(axis, info.velocity) } else { 0.0 };
                // One write carrying target and velocity: the follower's
                // next retarget consumes the hand-off and coasts.
            let target = release_target(value.get(), velocity, &snap, bounds);
            if target != value.get() {
                raw.set_with_velocity(target, velocity);
            } else {
                raw.set(target);
            }
        };

        row.on_drag_start(drag_start)
            .on_drag_step(drag_step)
            .on_drag_end(drag_end)
    }
}


#[cfg(test)]
mod drag_value_tests {
    use super::*;

    #[test]
    fn a_release_picks_the_nearest_snap_point() {
        let target = release_target(44.0, 0.0, &[0.0, 50.0, 100.0], None);
        assert_eq!(target, 50.0, "44 is nearest the 50 point");
    }

    #[test]
    fn a_coast_without_snap_projects_the_velocity() {
        let target = release_target(100.0, 400.0, &[], None);
        assert_eq!(target, 200.0, "100 + 400 * 0.25");
    }

    #[test]
    fn a_release_clamps_to_the_bounds() {
        let target = release_target(100.0, 400.0, &[], Some((0.0, 120.0)));
        assert_eq!(target, 120.0);
    }

    #[test]
    fn a_snap_lands_inside_the_bounds_even_when_nearest_is_outside() {
        let target = release_target(110.0, 0.0, &[0.0, 200.0], Some((0.0, 120.0)));
        assert_eq!(target, 120.0, "nearest snap 200 clamps to the top bound");
    }
}
