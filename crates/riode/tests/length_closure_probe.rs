// Responsibility: Pin that a `Length` slot takes a closure returning a number — the spelling
// `IntoProp<Length>` cannot reach — and that it lands as a live binding rather than a frozen number.

//! The blanket `IntoProp<T>` impl keys the prop type to the closure's *output*, so `move || x * 0.6`
//! becomes a `Prop<f32>` and never reaches a `Length` slot; two blanket impls over the same `F` would
//! overlap, so no `IntoProp` impl can bridge it. `IntoLength` asks the other question — *what distance
//! is this?* — and one blanket answers for every callable whose output converts.
//!
//! This file is that trait's gate. The compile is most of it: `fs`, `x` and `gap-y` each take a
//! closure here, and a regression turns the file into a compile error. The assertion adds the half a
//! compile cannot state — the closure must arrive as a *binding*, so the value is re-read rather than
//! captured at build.

use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};

#[test]
fn a_closure_reaches_a_length_slot_as_a_live_binding() {
    let runtime = std::rc::Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(std::rc::Rc::clone(&runtime));

    let offset = cx.enter(|| use_signal(4.0f32));
    let gap = cx.enter(|| use_signal(6.0f32));

    let posed = cx.enter_keyed("pose", || {
        view! { <g absolute x={move || offset.get()} y={move || 0.0} w=10.0 h=10.0 /> }
    });
    let spaced = cx.enter_keyed("gap", || view! { <col gap-y={move || gap.get() * 2.0} /> });

    // The type size is the other door — a leaf prop rather than a container one — so the compile of
    // this statement is its gate.
    let _run = view! { <text fs={move || offset.get() * 3.0}>"derived"</text> };

    runtime.borrow_mut().end_build_window(true);

    let posed = posed.into_def();
    let pose = posed.bindings.pose.as_ref().expect("a closure pose is a binding");
    assert!(
        pose.x.is_some(),
        "`x=` given a closure is read on the drain, not captured at build"
    );
    // A closure gap folds through the layout override, so the value the container reports is the one
    // the closure read — and the drain stays open, which is what keeps it following the signal.
    let gap = spaced.into_def().layout.gap_y.expect("the gap reached the layout");
    assert_eq!(
        gap.signed(),
        12.0,
        "the closure's answer (6 * 2) is the gap the container lays out with"
    );
}
