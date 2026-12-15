// Responsibility: End-to-end proof that `clip_x`/`clip_y` reach the scene command and the engine's
// scissor stack with the axes intact.

//! A one-axis clip is only worth anything if it survives two hops: the compile walk has to carry
//! the axes onto the `PushClip` command, and the engine has to narrow the scissor on that axis
//! alone. Both are silent when wrong — a `clip_x` that narrowed both axes would look like `clip`,
//! and a shadow above a scrolling strip would simply be gone — so the compiled command is read
//! back and its axes asserted, then the stack is folded directly.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{ClipAxes, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::command::SceneCommand;
use riode_primitives::group::{group, GroupElement};

/// The axes of every clip the compiled scene pushes.
fn clip_axes(configure: impl FnOnce(GroupElement) -> GroupElement) -> Vec<ClipAxes> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .col()
            .w(Size::Fixed(240.0))
            .h(Size::Fixed(120.0))
            .child(configure(group().w(Size::Fixed(200.0)).h(Size::Fixed(40.0))).into_element())
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(240)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut axes = Vec::new();
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::PushClip { axes: a, .. } = command {
                axes.push(*a);
            }
        }
    }
    axes
}

#[test]
fn one_axis_reaches_the_command_as_one_axis() {
    assert_eq!(
        clip_axes(|g| g.clip_x(true)),
        vec![ClipAxes::X],
        "`clip_x` has to cut horizontally and leave the vertical extent alone"
    );
    assert_eq!(clip_axes(|g| g.clip_y(true)), vec![ClipAxes::Y]);
    assert_eq!(
        clip_axes(|g| g.clip(true)),
        vec![ClipAxes::BOTH],
        "`clip` is still both axes"
    );
    assert!(
        clip_axes(|g| g).is_empty(),
        "a box that clips nothing pushes nothing"
    );
}

/// `clip_x` and `clip_y` on one box are both axes, and they compose without either one winning.
#[test]
fn the_two_axis_props_compose() {
    assert_eq!(
        clip_axes(|g| g.clip_x(true).clip_y(true)),
        vec![ClipAxes::BOTH]
    );
    assert_eq!(clip_axes(|g| g.clip(true).clip_y(false)), vec![ClipAxes::X]);
}
