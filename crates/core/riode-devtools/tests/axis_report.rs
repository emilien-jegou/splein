// Responsibility: Proves the inspector reports a component's declared axes — the half of the surface a
// `@name` condition depends on and the view cannot show.
//
// The failure mode this answers: an axis that "does nothing" looks identical at the call site whether
// the body publishes it, the call site wrote it once, or nothing feeds it at all. The report says
// which, per declared name, with the flag's value. That is the whole gate for the devtools item: the
// panel paints from this, so the data has to be right before the drawing is worth checking by hand.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::{AxisKind, AxisSource};
use riode_core::reactive::{Cx, ReactiveRuntime, use_signal};
use riode_core::runtime::Engine;
use riode_devtools::sample_boxes;
use riode_core::dsl::IntoElement;
use riode_macros::{axes, component, expose};
use riode_elements_macros::view;

/// The fixture lives in a module: `#[component]` exports its dispatch macro at the crate root, and
/// two of them in one file collide there.
mod panel {
    use super::*;

    #[axes]
    pub struct PanelAxes {
        /// Published by the body.
        pub open: bool,
        /// Written once by the call site.
        pub pinned: bool,
        /// Declared, and nothing feeds it — the shape of a broken invitation.
        pub idle: bool,
    }

    #[component]
    pub fn Panel(#[axe(group)] axes: PanelAxes) -> impl IntoElement {
        let open = use_signal(false);
        expose!(open = open);
        view! { <g @=axes w=100.0 h=100.0 /> }
    }
}

use panel::{Panel, PanelProps};

/// One box's axes, as the inspector samples them.
fn axes_of_a_mounted_panel() -> Vec<riode_core::dsl::axis::AxisReport> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || {
        view! { <Panel @pinned={true} /> }.into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let boxes = engine
        .nodes()
        .with_arena(|arena, root| sample_boxes(arena, root, riode_core::foundation::ResolvedRect::new(0.0, 0.0, 200.0, 200.0)));
    boxes
        .iter()
        .flat_map(|b| b.axes.clone())
        .collect::<Vec<_>>()
}

#[test]
fn the_report_names_every_declared_axis_with_what_feeds_it() {
    let axes = axes_of_a_mounted_panel();
    assert_eq!(axes.len(), 3, "all three declared names are reported");

    let open = axes.iter().find(|a| a.name == "open").expect("open");
    assert_eq!(
        open.source,
        AxisSource::Published,
        "`expose!` is the source, so the read stays live"
    );
    assert_eq!(open.flag, Some(false), "the body's signal starts closed");
    assert_eq!(open.kind, AxisKind::Momentary);

    let pinned = axes.iter().find(|a| a.name == "pinned").expect("pinned");
    assert_eq!(
        pinned.source,
        AxisSource::Written,
        "a call-site override is a value written once, not a source"
    );
    assert_eq!(pinned.flag, Some(true));

    let idle = axes.iter().find(|a| a.name == "idle").expect("idle");
    assert_eq!(
        idle.source,
        AxisSource::Unbound,
        "declared and unfed is the answer an author cannot get from the view"
    );
    assert_eq!(idle.flag, None, "nothing answers, so nothing is shown");
}

/// A plain `<g>` claims the engine's own five names, and before anything touches it every one of them
/// is unfed — which is the state a panel has to be able to say out loud, because "hovered is false"
/// and "nothing feeds hovered" look identical at a call site.
#[test]
fn a_plain_box_reports_the_engines_own_names_as_unfed() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("plain", || {
        view! { <g w=50.0 h=50.0 /> }.into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 100, 100);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let boxes = engine
        .nodes()
        .with_arena(|arena, root| sample_boxes(arena, root, riode_core::foundation::ResolvedRect::new(0.0, 0.0, 100.0, 100.0)));
    let axes = boxes
        .iter()
        .flat_map(|b| b.axes.clone())
        .collect::<Vec<_>>();
    // Momentary names: nothing has happened to this box, so nothing feeds them.
    for name in ["hovered", "pressed", "focused"] {
        let axis = axes
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("{name}"));
        assert_eq!(
            axis.source,
            AxisSource::Unbound,
            "`{name}` is declared by every box and fed only by an event"
        );
    }
    // `selected` is *written* off rather than unfed: the selection rule clears it at build, so it
    // reads `false` and the report says why. `disabled` has no such latch, so it stays unfed — the two
    // look the same through `if @name` and are not the same thing.
    let selected = axes.iter().find(|a| a.name == "selected").expect("selected");
    assert_eq!(selected.source, AxisSource::Written);
    assert_eq!(selected.flag, Some(false));
    let disabled = axes.iter().find(|a| a.name == "disabled").expect("disabled");
    assert_eq!(disabled.source, AxisSource::Unbound);
}
