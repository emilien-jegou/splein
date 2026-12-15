// Responsibility: Proof that `transition=` routes gated changes through the animated layer.

//! A gate activating or deactivating must follow the transition, not snap:
//! the first read sits at the gate's target (the cell starts at it), a
//! deactivation moves toward the base without ever jumping there, and a
//! rebuild retargets rather than restarting (velocity kept).

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;

#[test]
fn a_gated_change_follows_the_transition_instead_of_snapping() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));

    let (root, x, hovered) = cx.enter_keyed("gate", || {
        let hovered = Signal::new(Rc::clone(&runtime), true);
        let def = crate::group::build()
            .transition("0.2s ease-out")
            .gated(
                {
                    let hovered = hovered;
                    move || hovered.get()
                },
                |g| g.x(100.0),
            )
            .into_def();
        let element = riode_core::dsl::IntoElement::into_element(
            crate::group::build().h(120.0).child_segments(Vec::new()),
        );
        let x = def.bindings.pose.as_ref().and_then(|pose| pose.x.clone());
        (element, x, hovered)
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(320)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let x = x.expect("the gated x resolves through a pose binding");
    // The gate is active: the follower sits at its target.
    assert_eq!(x(), 100.0);

    // The gate deactivates: the value must move home, not jump.
    hovered.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mid = x();
    assert!(
        mid > 0.0 && mid < 100.0,
        "the first frames after a deactivation must be between the gate and the base, got {mid}"
    );

    // ...and arrive.
    for _ in 0..60 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let settled = x();
    assert!(
        (settled - 0.0).abs() < 0.5,
        "the value settles at the base after the transition, got {settled}"
    );
}
