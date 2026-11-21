// Responsibility: Responsive grid math calculation and declarative <AutoGrid> component.

use crate::group::group;
use riode_core::dsl::element::{Element, IntoElement};
use riode_core::reactive::Signal;
use std::rc::Rc;

pub fn columns_for(avail: f32, min_child: f32, gap: f32) -> (u32, f32) {
    let avail = if avail.is_finite() {
        avail.max(0.0)
    } else {
        0.0
    };
    let min_child = if min_child.is_finite() {
        min_child.max(1.0)
    } else {
        1.0
    };
    let gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
    let mut cols = ((avail + gap) / (min_child + gap)).floor() as u32;
    cols = cols.max(1);
    let child_w = if cols == 1 {
        avail
    } else {
        ((avail - gap * (cols - 1) as f32) / cols as f32).max(0.0)
    };
    (cols, child_w)
}

#[allow(non_snake_case)]
pub fn AutoGrid(
    width: Signal<f32>,
    min_child: f32,
    gap: f32,
    children: Vec<Element>,
) -> impl IntoElement {
    let kids = Rc::new(children);
    group()
        .col()
        .w(width)
        .h("fit")
        .gap(gap)
        .child_segments(vec![riode_core::dsl::ChildSegment::Dynamic(Rc::new(
            move || {
                let w = width.get();
                let (cols, child_w) = columns_for(w, min_child, gap);
                kids.chunks(cols.max(1) as usize)
                    .map(|chunk| {
                        group()
                            .row()
                            .w("fill")
                            .h("fit")
                            .gap(gap)
                            .children(
                                chunk
                                    .iter()
                                    .map(|cell| {
                                        group()
                                            .w(child_w)
                                            .h("fit")
                                            .children([cell.clone()])
                                            .into_element()
                                    })
                                    .collect::<Vec<_>>(),
                            )
                            .into_element()
                    })
                    .collect()
            },
        ))])
        .into_element()
}
