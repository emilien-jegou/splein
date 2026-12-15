// Responsibility: End-to-end proof that `gap_x`/`gap_y` mean horizontal and
// vertical spacing in every direction (T5.5).

//! A 3-child column, then the same children in a row: the physical names must
//! space the same axis of the screen whichever way the flow runs. `gap_y` in a
//! col widens the vertical stack; `gap_x` in a col does nothing to it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::group;

/// Y positions of three 10-px children stacked in a 100×100 col.
fn col_child_ys(gap_x: f32, gap_y: f32) -> Vec<f32> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .col()
            .w(Size::Fixed(100.0))
            .h(Size::Fixed(100.0))
            .gap_x(gap_x)
            .gap_y(gap_y)
            .child(box10())
            .child(box10())
            .child(box10())
            .into_element()
    });
    child_positions(&runtime, root)
        .iter()
        .map(|p| p.1)
        .collect()
}

/// X positions of three 10-px children in a 100×100 row, `gap_x` applied.
fn row_child_xs(gap_x: f32) -> Vec<f32> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .row()
            .w(Size::Fixed(100.0))
            .h(Size::Fixed(100.0))
            .gap_x(gap_x)
            .child(box10())
            .child(box10())
            .child(box10())
            .into_element()
    });
    child_positions(&runtime, root)
        .iter()
        .map(|p| p.0)
        .collect()
}

fn box10() -> Element {
    group()
        .w(Size::Fixed(10.0))
        .h(Size::Fixed(10.0))
        .into_element()
}

fn child_positions(runtime: &Rc<RefCell<ReactiveRuntime>>, root: Element) -> Vec<(f32, f32)> {
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(runtime))
        .root(root)
        .width(100)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.with_arena(|arena, root_id| {
        arena
            .children(root_id)
            .iter()
            .map(|id| {
                let r = arena.get(*id).resolved_rect;
                (r.x, r.y)
            })
            .collect()
    })
}

#[test]
fn gap_y_is_the_vertical_gap_of_a_col() {
    let ys = col_child_ys(0.0, 12.0);
    assert_eq!(ys, vec![0.0, 22.0, 44.0], "gap_y stacks the col vertically");
}

#[test]
fn gap_x_in_a_col_does_not_move_children_vertically() {
    let ys = col_child_ys(24.0, 0.0);
    assert_eq!(
        ys,
        vec![0.0, 10.0, 20.0],
        "gap_x is horizontal, even in a col"
    );
}

#[test]
fn gap_x_is_the_horizontal_gap_of_a_row() {
    let xs = row_child_xs(12.0);
    assert_eq!(xs, vec![0.0, 22.0, 44.0]);
}
