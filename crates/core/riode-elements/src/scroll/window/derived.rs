// Responsibility: The window's five derivations over one config — the extent each axis must report,
// the mounted range, the visible range, and the two extents as the `f32` a box states.
//
// Built on the first read rather than in `ScrollWindow::new`: `Computed::new` evaluates its closure
// immediately, so deriving at construction would settle the config before the fluent builders ran,
// and `.span(..)`, `.spans(..)` or `.origin(..)` would take effect only once the area next moved.

use super::range::{clamp_range, index_range};
use super::units::{axis_extent, local_at, wire_eaten, AxisExtent};
use super::{CoordRange, Spec};
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::computed::Computed;
use riode_core::reactive::ReactiveRuntime;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The window's derived state, built on the first read and kept after.
#[derive(Clone)]
pub(super) struct Derived {
    pub(super) extent: Computed<(f64, f64)>,
    pub(super) window: Computed<CoordRange>,
    pub(super) visible: Computed<CoordRange>,
    pub(super) height: Computed<f32>,
    pub(super) width: Computed<f32>,
}

/// Builds the five derivations. Called once per window, from `ScrollWindow::derived`.
pub(super) fn derive(spec: &Rc<RefCell<Spec>>, runtime: &Rc<RefCell<ReactiveRuntime>>) -> Derived {
    let claimed = Rc::new(Cell::new((0.0f64, 0.0f64)));
    let warned = Rc::new(Cell::new(false));
    let extent = Computed::new(Rc::clone(runtime), {
        let spec = Rc::clone(spec);
        move || claimed_extent(&spec.borrow(), &claimed, &warned)
    });
    let overscan = spec.borrow().overscan;
    let window = Computed::new(Rc::clone(runtime), {
        let spec = Rc::clone(spec);
        move || cell_range(&spec.borrow(), overscan)
    });
    let visible = Computed::new(Rc::clone(runtime), {
        let spec = Rc::clone(spec);
        move || cell_range(&spec.borrow(), 0)
    });
    let height = Computed::new(Rc::clone(runtime), {
        let extent = extent.clone();
        move || extents(extent.get().0)
    });
    let width = Computed::new(Rc::clone(runtime), {
        let extent = extent.clone();
        move || extents(extent.get().1)
    });
    Derived {
        extent,
        window,
        visible,
        height,
        width,
    }
}

/// What each axis must report as its extent: exact when bounded, ratcheted when open.
///
/// The offsets are read in the window's own space, so an axis whose index 0 sits below its content's
/// top-left ratchets from where it actually is.
fn claimed_extent(spec: &Spec, claimed: &Cell<(f64, f64)>, warned: &Cell<bool>) -> (f64, f64) {
    let visible = spec.area.visible.get();
    let (claimed_rows, claimed_cols) = claimed.get();
    let rows = axis_extent(AxisExtent {
        track: &spec.rows,
        span: spec.row_span,
        offset: local_at(visible.y, spec.origin.1),
        viewport: f64::from(visible.height),
        grow: spec.grow,
        lead: spec.lead,
        claimed: claimed_rows,
    });
    let cols = match &spec.cols {
        Some(track) => axis_extent(AxisExtent {
            track,
            span: spec.col_span,
            offset: local_at(visible.x, spec.origin.0),
            viewport: f64::from(visible.width),
            grow: spec.grow,
            lead: spec.lead,
            claimed: claimed_cols,
        }),
        None => f64::from(visible.width),
    };
    claimed.set((rows, cols));
    report_eaten_wire(spec, (rows, cols), visible, warned);
    (rows, cols)
}

/// The indices a viewport covering `visible` touches on both axes.
pub(super) fn cell_range(spec: &Spec, overscan: usize) -> CoordRange {
    let visible = spec.area.visible.get();
    CoordRange {
        rows: clamp_range(
            index_range(
                &spec.rows,
                local_at(visible.y, spec.origin.1),
                f64::from(visible.height),
                overscan,
            ),
            spec.row_span,
        ),
        cols: match &spec.cols {
            Some(track) => clamp_range(
                index_range(
                    track,
                    local_at(visible.x, spec.origin.0),
                    f64::from(visible.width),
                    overscan,
                ),
                spec.col_span,
            ),
            None => 0..1,
        },
    }
}

/// A scroll extent as the `f32` a computed property publishes.
///
/// An extent arrives as `f64` from the track and is drawn as `f32`: the narrowing is the
/// grammar's own precision, stated once instead of at each of the two axes.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's extents are `f32` and this is the one door into it"
)]
fn extents(value: f64) -> f32 {
    value as f32
}

/// Says the sized-wrapper mistake once, if the viewport's measurement contradicts the window's claim.
///
/// Silent otherwise: the content still scrolls, `max` is short, the tail is unreachable, and nothing
/// in the frame says why (see `units::wire_eaten` for the rule). Once per window, because the answer
/// cannot change without the tree being rebuilt.
fn report_eaten_wire(
    spec: &Spec,
    stated: (f64, f64),
    visible: ResolvedRect,
    warned: &Cell<bool>,
) {
    if warned.get() {
        return;
    }
    let max = spec.area.max.get();
    let (rows, cols) = stated;
    let rows_eaten = wire_eaten(rows, max.y, visible.height);
    let cols_eaten = spec.cols.is_some() && wire_eaten(cols, max.x, visible.width);
    if !(rows_eaten || cols_eaten) {
        return;
    }
    warned.set(true);
    riode_core::runtime::frame_trace::event(
        "scroll.extent",
        format_args!(
            "stated={rows:.0}x{cols:.0} measured={:.0}x{:.0} — the content box the viewport measured \
             is not the window's, so the stated extent never arrived (drop the sized wrapper)",
            f64::from(max.y) + f64::from(visible.height),
            f64::from(max.x) + f64::from(visible.width),
        ),
    );
}
