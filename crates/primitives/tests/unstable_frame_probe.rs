// Responsibility: Proof that a view which re-dirties itself is stopped at the frame's budget and reported.

//! An axis feeding a prop that writes the same axis is a cycle: the paint binding reads the signal
//! and writes it, so the drain can never settle. The engine must not spin — the budget is what stops
//! the work — but it also must not be *silent*, because "the window is at 100% CPU" is not a
//! diagnosis. So the frame files one `unstable` incident, with the stuck nodes as its detail, and a
//! repeat is a count rather than a second row.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, Sizing};
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::incident::{self, IncidentKind};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Every read also writes, so the node's paint arm re-dirties the subscriber it was evaluated
    /// for — the shortest cycle a view can write by accident.
    #[component]
    fn Spinner() -> impl IntoElement {
        let spin = use_signal(false);
        view! {
            <g
                key={"spinner"}
                h=40.0
                w={move || {
                    let on = spin.get();
                    spin.toggle();
                    Sizing::of(if on { Size::Fixed(100.0) } else { Size::Fixed(50.0) })
                }}
            />
        }
    }

    #[test]
    fn a_frame_that_cannot_settle_is_reported_once_not_per_frame() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("spinner-root", || SpinnerProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(100)
            .call();
        let run = engine.run_id();
        runtime.borrow_mut().end_build_window(true);

        let unsettled = |run: u64| {
            incident::incidents()
                .into_iter()
                .filter(|incident| incident.run == run && incident.kind == IncidentKind::Unstable)
                .collect::<Vec<_>>()
        };

        // The first frame stops at the budget and says so.
        engine.advance(1.0 / 60.0);
        let report = engine.frame();
        let filed = unsettled(run);
        assert_eq!(filed.len(), 1, "one row for the loop, not one per pass");
        assert!(
            filed[0].message.contains("did not settle"),
            "the message names what happened: {}",
            filed[0].message
        );
        assert!(
            filed[0]
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("node")),
            "the detail names the stuck bindings"
        );

        // The next frame does *not* hit the wall: the signature is damped, so the loop pays one pass
        // instead of the budget. This is the difference between a diagnosis and a bill — the row is
        // already filed, and a value that will never settle must not cost sixteen passes a frame.
        let budget = report.stats.drain_passes;
        engine.advance(1.0 / 60.0);
        let damped = engine.frame();
        assert!(
            damped.stats.drain_passes < budget,
            "the damped frame paid {} passes, as many as the frame before it ({budget})",
            damped.stats.drain_passes
        );
        assert_eq!(
            unsettled(run).len(),
            1,
            "damping is not a second row either"
        );

        // And it stays damped: five frames later the cost is still one pass per frame, not the budget.
        for _ in 0..5 {
            engine.advance(1.0 / 60.0);
            let steady = engine.frame();
            assert!(
                steady.stats.drain_passes < budget,
                "a damped frame went back to paying the whole budget"
            );
        }

        // The engine is still alive and still presenting: a cycle degrades the view, it does not
        // take the process down.
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
}
