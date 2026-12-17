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
// Bounds are held during the drag: hard-clamped unless the spec asks for
// elasticity, in which case the value gives past the bound the way a rubber band
// does (see `resist`). The release always lands inside the bounds — the give is a
// pointer-following affordance, not a place to stop.

use crate::drag_spec::DragSpec;
use crate::group::handlers::Behavior;
use crate::group::GroupElement;
use riode_core::anim::Transition;
use riode_core::foundation::Point;
use riode_core::input::DragInfo;
use riode_core::reactive::{use_signal, Signal};
use std::cell::RefCell;
use std::rc::Rc;

/// The drag axis.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum DragAxis {
    /// Horizontal — the default, because sideways is what a sheet and a carousel do.
    #[default]
    X,
    /// Vertical.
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
    elastic: f32,
}

impl DragSpec {
    /// Binds this spec to the node being built: the drag's two signals, recalled across
    /// rebuilds.
    ///
    /// The subject is the spec, so the verb is a method on it — `drag!("x snap=0,110,220
    /// elastic=0.15 momentum").bind()`. The grammar form is checked while compiling;
    /// `DragSpec`'s fields and chain are the spelling for a spec assembled from live data,
    /// and the two reach the same `bind`:
    ///
    /// ```ignore
    /// let drag = drag!("x snap=0,50,100 momentum").bind();
    /// let drag = DragSpec::default().axis(DragAxis::X).momentum().bind();
    /// ```
    ///
    /// The raw target is allocated first and the transitioned value follows it, so the slot
    /// order is fixed whichever spelling built the spec.
    pub fn bind(self) -> DragValue {
        let raw = use_signal(0.0);
        let value = self
            .transition
            .unwrap_or_else(Transition::snappy)
            .bind(raw);
        DragValue {
            raw,
            value,
            axis: self.axis,
            snap: Rc::new(self.snap),
            bounds: self.bounds,
            momentum: self.momentum,
            elastic: self.elastic,
        }
    }
}

/// What the value shows for a pointer position outside the bounds.
///
/// With no elasticity this is the hard clamp it has always been. With
/// `elastic`, the value follows the pointer one-for-one *at* the bound and then
/// falls off hyperbolically, so the visible overshoot approaches
/// `elastic × (high - low)` and never reaches it:
///
/// ```text
/// shown = limit · (1 - 1 / (1 + excess / limit)),  limit = elastic · (high - low)
/// ```
///
/// The derivative at `excess = 0` is exactly `1`: no seam where the drag enters
/// the rubber band, which is the whole reason for the formula. Normalizing by the
/// bounded range rather than by an absolute pixel count is what makes the same
/// `elastic=0.15` feel the same on a 40 px toggle and a 900 px sheet.
fn resist(value: f32, bounds: Option<(f32, f32)>, elastic: f32) -> f32 {
    let Some((low, high)) = bounds else {
        return value;
    };
    let (low, high) = if low <= high { (low, high) } else { (high, low) };
    if !(low.is_finite() && high.is_finite() && value.is_finite()) {
        return value;
    }
    // A give of zero is the hard clamp, and a non-finite one is a spec that
    // never meant anything: both fall back rather than propagate into the frame.
    if !elastic.is_finite() {
        return value.clamp(low, high);
    }
    let limit = elastic * (high - low);
    if limit <= 0.0 {
        return value.clamp(low, high);
    }
    let (bound, excess) = if value < low {
        (low, low - value)
    } else if value > high {
        (high, value - high)
    } else {
        return value;
    };
    let shown = limit * (1.0 - 1.0 / (1.0 + excess / limit));
    if value < low {
        bound - shown
    } else {
        bound + shown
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
        let elastic = self.elastic;

        // Grab memory lives across the two callbacks; the start records it.
        //
        // The pointer it records is the *press*, not the sample that reported the drag: a drag begins
        // once the pointer has travelled the router's slop, and `drag-start` reports where it is at
        // that moment. Taking that as the anchor spends the slop on nothing — the knob then lags the
        // finger by those points for the rest of the gesture, and a drag shorter than the slop moves
        // the value not at all while the finger is demonstrably on it.
        let grab_cell = Rc::new(RefCell::new((0.0_f32, 0.0_f32)));
        let drag_start = {
            let grab_cell = Rc::clone(&grab_cell);
            move |info: &DragInfo| {
                let press = Point::new(
                    info.position.x - info.delta.x,
                    info.position.y - info.delta.y,
                );
                *grab_cell.borrow_mut() = (axis_of(axis, press), value.get());
            }
        };
        let drag_step = {
            move |info: &DragInfo| {
                let (pointer, base) = *grab_cell.borrow();
                let v = base + (axis_of(axis, info.position) - pointer);
                let v = resist(v, bounds, elastic);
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
    fn a_zero_elasticity_holds_the_bound_hard() {
        assert_eq!(resist(130.0, Some((0.0, 100.0)), 0.0), 100.0);
        assert_eq!(resist(-20.0, Some((0.0, 100.0)), 0.0), 0.0);
        assert_eq!(resist(-20.0, None, 0.5), -20.0, "no bounds, nothing to resist");
    }

    #[test]
    fn elasticity_gives_past_the_bound_without_a_seam() {
        let bounds = Some((0.0, 100.0));
        // limit = 0.2 * 100 = 20 px of visible give, asymptotically.
        let just_past = resist(105.0, bounds, 0.2);
        assert!(
            (just_past - 104.0).abs() < 0.2,
            "one-for-one at the bound, got {just_past}"
        );
        let far = resist(1000.0, bounds, 0.2);
        assert!(far > 100.0 && far < 120.0, "asymptote is the limit, got {far}");
        assert!(
            resist(200.0, bounds, 0.2) > just_past,
            "the give stays monotone"
        );
    }

    #[test]
    fn elasticity_never_shrinks_the_range_it_is_given() {
        assert_eq!(resist(50.0, Some((0.0, 100.0)), 0.2), 50.0, "inside is untouched");
        assert_eq!(resist(50.0, Some((100.0, 0.0)), 0.2), 50.0, "inverted bounds");
    }

    #[test]
    fn a_snap_lands_inside_the_bounds_even_when_nearest_is_outside() {
        let target = release_target(110.0, 0.0, &[0.0, 200.0], Some((0.0, 120.0)));
        assert_eq!(target, 120.0, "nearest snap 200 clamps to the top bound");
    }
}
