// Responsibility: `ScrollWindow::on_reach` — turning window movement into one `Reach` per edge
// crossing, so a prefetching app grows its data once per crossing instead of once per frame.

use super::range::{crossings, side_of, Side};
use super::units::{Edge, Reach};
use super::ScrollWindow;
use riode_core::reactive::hooks::use_effect_post_layout;
use std::cell::Cell;
use std::rc::Rc;

/// One axis of an `(rows, cols)` extent pair, by index.
fn axis_extent_of(pair: (f64, f64), axis: usize) -> f64 {
    if axis == 0 {
        pair.0
    } else {
        pair.1
    }
}

/// The edge a side reports on its axis.
fn edge_for(side: Side, axis: usize) -> Edge {
    match (axis, side) {
        (0, Side::Start) => Edge::Top,
        (0, Side::End) => Edge::Bottom,
        (_, Side::Start) => Edge::Left,
        (_, Side::End) => Edge::Right,
    }
}

impl ScrollWindow {
    /// Calls `f` once per edge crossing, from the post-layout slot.
    ///
    /// Once per crossing, not once per frame: the edge fires when the window enters the lead band and
    /// re-arms only after the window has left it, so a handler that appends a page does not fire sixty
    /// times over the sixty frames of that scroll. Advisory only — growing the data is the app's job.
    pub fn on_reach(&self, f: impl Fn(Reach) + 'static) {
        let spec = Rc::clone(&self.spec);
        let derived = self.derived();
        let window = derived.window;
        let extent = derived.extent;
        let seen_extent = Rc::new(Cell::new((0.0f64, 0.0f64)));
        let armed = Rc::new(Cell::new((None::<Side>, None::<Side>)));
        use_effect_post_layout(move |_dt| {
            let cells = window.get();
            let (row_span, col_span) = {
                let spec = spec.borrow();
                (spec.row_span, spec.col_span)
            };
            // An open axis has no `end` to compare against, so the audited case — a feed that
            // appends a page — could never see `Edge::Bottom`: `side_of` needs a bound. The
            // reachable equivalent is *the claim grew*, which is this axis saying "you have
            // consumed past what was loaded". Bounded axes keep the index comparison, exact.
            let now = extent.get();
            let previous_extent = seen_extent.replace(now);
            let grew = |axis: usize| {
                axis_extent_of(now, axis) > axis_extent_of(previous_extent, axis) + 1e-6
            };
            let sides = [
                side_of(&cells.rows, row_span)
                    .or_else(|| (row_span.is_open() && grew(0)).then_some(Side::End)),
                side_of(&cells.cols, col_span)
                    .or_else(|| (col_span.is_open() && grew(1)).then_some(Side::End)),
            ];
            let before = armed.get();
            let (state, fired) = crossings([before.0, before.1], sides);
            armed.set((state[0], state[1]));
            for (axis, side) in fired.into_iter().flatten() {
                f(Reach {
                    edge: edge_for(side, axis),
                    cells: cells.clone(),
                });
            }
        });
    }
}
