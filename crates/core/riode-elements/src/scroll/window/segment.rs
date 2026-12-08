// Responsibility: Turning a resolved window into a drain-time child segment — one keyed, absolutely
// placed box per cell, at the track position the geometry says it occupies.

use super::super::imports::*;
use super::Spec;
use riode_core::dsl::element::Element;
use riode_core::dsl::{ChildSegment, IntoElement};
use riode_core::foundation::Size;
use riode_core::reactive::computed::Computed;
use riode_core::reactive::Cx;
use std::cell::RefCell;
use std::rc::Rc;

/// Builds the segment.
///
/// The closure is re-run by the scheduler in the commit that drained the area's offset write, which is
/// what keeps the mounted cells in the frame that scrolled: the II.18.24 defect is exactly a window
/// read from a component body instead of from here. The spec borrow is released before any cell is
/// built, because a cell body may read the same window back.
pub(super) fn segment(
    spec: Rc<RefCell<Spec>>,
    window: Computed<super::CoordRange>,
    build: impl Fn(usize, usize) -> Element + 'static,
) -> ChildSegment {
    ChildSegment::Dynamic(Rc::new(move || {
        cells(Rc::clone(&spec), Some(window.clone()), &build)
    }))
}

/// The same cells, as a `Vec`, for a builder that has already resolved the area it indexes — a
/// context prop can only be read where a segment builder runs, so a component whose viewport is a
/// prop asks for the cells rather than for the segment.
pub(super) fn cells(
    spec: Rc<RefCell<Spec>>,
    window: Option<Computed<super::CoordRange>>,
    build: impl Fn(usize, usize) -> Element,
) -> Vec<Element> {
    // A memoised range for a window built in a body; a direct read for one built in a segment. The
    // direct read is what makes the segment re-run: a drain's reads are what subscribe it, and a memo
    // created *inside* the drain is disposed with it, taking the subscription with it.
    let range = match &window {
        Some(window) => window.get(),
        None => {
            let spec = spec.borrow();
            super::derived::cell_range(&spec, spec.overscan)
        }
    };
    let slots = {
        let spec = spec.borrow();
        let mut slots = Vec::with_capacity(range.rows.len().saturating_mul(range.cols.len()));
        for row in range.rows.clone() {
            let y = spec.rows.start(row);
            let h = spec.rows.size(row);
            for col in range.cols.clone() {
                slots.push(Slot {
                    row,
                    col,
                    x: spec.cols.as_ref().map(|cols| cols.start(col)),
                    w: spec.cols.as_ref().map(|cols| cols.size(col)),
                    y,
                    h,
                });
            }
        }
        slots
    };
    slots.into_iter().map(|slot| place(slot, &build)).collect()
}

/// Where one cell sits: absolute in content pixels, so a cell never has to state its own geometry.
///
/// "Content pixels" are the window's own space — [`super::ScrollWindow::origin`] is where index 0
/// sits, so a canvas with dead space above it gets cell 0 at 0 here and the ancestor group's paint
/// translation moves it into place. The two halves are stated in different crates' terms and must
/// agree; the window owns the arithmetic, the builder owns the translation.
struct Slot {
    row: usize,
    col: usize,
    x: Option<f64>,
    y: f64,
    w: Option<f32>,
    h: f32,
}

/// A slot coordinate as the `f32` the layout grammar takes.
///
/// Slots are placed in `f64` and drawn in `f32`: the narrowing is the DSL's own precision, and
/// it is stated once instead of at each of the four places a slot's coordinate is read.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's positions are `f32` and this is the one door into it"
)]
fn position(value: f64) -> f32 {
    value as f32
}

fn place(slot: Slot, build: &impl Fn(usize, usize) -> Element) -> Element {
    let key = format!("cell-{}-{}", slot.row, slot.col);
    let child = build(slot.row, slot.col);
    let ty = position(slot.y);
    let element = match (slot.x, slot.w) {
        // Two axes: the slot is the column's width, positioned in content space.
        (Some(x), Some(w)) => view! {
            <g key={key.clone()} absolute=true ml={position(x)} mt=ty w=w h={slot.h} clip>{child}</g>
        }
        .into_element(),
        // One axis: the row fills the viewport's width.
        _ => view! {
            <g key={key.clone()} absolute=true mt=ty w={Size::Percent(1.0)} h={slot.h}>{child}</g>
        }
        .into_element(),
    };
    match Cx::current() {
        Some(cx) => cx.enter_keyed(key, || element),
        None => element,
    }
}
