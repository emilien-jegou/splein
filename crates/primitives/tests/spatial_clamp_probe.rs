// Responsibility: End-to-end proof that `within` keeps a placed box inside the window or another box, and that a box too big for the region says so.

//! Three facts, one word. `within={Boundary::WINDOW}` is the case the feature exists for: a tooltip
//! centred over a trigger near the edge must slide inward instead of hanging off the screen.
//! `within={panel}` proves the boundary is a *region*, not a window mode, and that the box it names
//! joins the placement order like any other reading. The third case is the one no arithmetic can fix:
//! a box wider than its region cannot be kept inside it, so it stays where its own coordinate put it
//! and one incident says so.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::boundary::Boundary;
use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;
    use riode_core::dsl::flip::use_ref;

    /// A fixed tooltip centred over a trigger that sits 20 px from the window's right edge.
    ///
    /// Its own width is 100, so centring it on the trigger would put 50 px of it off the screen: this
    /// is the box that cannot be written correctly with a coordinate alone.
    #[component]
    pub fn Tooltip() -> impl IntoElement {
        let trigger = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="trigger" absolute left=180.0 top=100.0 w=40.0 h=20.0 bind-ref={trigger.clone()} />
                <g
                    key="tooltip"
                    position="fixed"
                    center-x={trigger.center_x()}
                    top=40.0
                    w=100.0
                    h=20.0
                    within={Boundary::WINDOW}
                />
            </g>
        }
    }

    /// The control: the same tooltip with no region, which is free to hang off the window.
    #[component]
    pub fn Unclamped() -> impl IntoElement {
        let trigger = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="trigger" absolute left=180.0 top=100.0 w=40.0 h=20.0 bind-ref={trigger.clone()} />
                <g
                    key="tooltip"
                    position="fixed"
                    center-x={trigger.center_x()}
                    top=40.0
                    w=100.0
                    h=20.0
                />
            </g>
        }
    }

    /// A second boundary source: kept inside another box's rect, 200 px to the right of its edge.
    #[component]
    pub fn InsidePanel() -> impl IntoElement {
        let panel = use_ref();
        view! {
            <g key="host" w="fill" h="fill">
                <g key="panel" absolute left=100.0 top=40.0 w=40.0 h=40.0 bind-ref={panel.clone()} />
                <g
                    key="badge"
                    position="fixed"
                    left={panel.right() + 200.0}
                    top={panel.top()}
                    w=20.0
                    h=20.0
                    within={panel.clone()}
                />
            </g>
        }
    }

    /// Wider than the window it is told to stay inside: no placement can satisfy both.
    #[component]
    pub fn Oversized() -> impl IntoElement {
        view! {
            <g key="host" w="fill" h="fill">
                <g
                    key="wide"
                    position="fixed"
                    left=20.0
                    top=10.0
                    w=300.0
                    h=20.0
                    within={Boundary::WINDOW}
                />
            </g>
        }
    }
}

const HOST: (u32, u32) = (240, 120);

/// Builds the host, lays it out for one frame, and returns the engine.
fn laid_out(root: fn() -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("clamp", root);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(HOST.0)
        .height(HOST.1)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// The rect of one keyed box, or a panic naming the key.
fn rect(engine: &Engine, key: &'static str) -> ResolvedRect {
    engine
        .nodes()
        .flow_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"))
}

#[test]
fn a_clamped_fixed_box_slides_inward_off_the_window_edge() {
    // Centred on the trigger at 200, so its leading edge wants 150 — and 100 wide means 250, which is
    // 10 px past a 240-wide window. Kept inside, it lands at 140.
    let engine = laid_out(|| probe::UnclampedProps::props().build());
    assert_eq!(
        rect(&engine, "tooltip").x,
        150.0,
        "without a region it hangs off"
    );

    let engine = laid_out(|| probe::TooltipProps::props().build());
    assert_eq!(rect(&engine, "tooltip").x, 140.0, "kept inside the window");
}

#[test]
fn a_region_can_be_another_box() {
    // `left` puts the badge at 340 — the panel's right edge plus 200 — and the region pulls it back to
    // the panel's trailing edge minus its own width. 40 wide at 100 means the region ends at 140.
    let engine = laid_out(|| probe::InsidePanelProps::props().build());
    assert_eq!(rect(&engine, "badge").x, 120.0);
    assert_eq!(rect(&engine, "badge").y, 40.0);
}

#[test]
fn a_box_wider_than_its_region_keeps_its_own_coordinate_and_says_so() {
    // 300 wide in a 240 window: keeping it inside would mean a negative coordinate, which hides the
    // leading edge the author asked for. It stays at 20 and one incident explains the fit.
    let engine = laid_out(|| probe::OversizedProps::props().build());
    assert_eq!(rect(&engine, "wide").x, 20.0);

    let filed: Vec<_> = engine
        .incidents()
        .into_iter()
        .filter(|filed| filed.message.contains("within"))
        .collect();
    assert_eq!(filed.len(), 1, "one incident, naming the oversize");
    assert!(
        filed[0].message.contains("300") && filed[0].message.contains("240"),
        "the incident carries both sizes: {}",
        filed[0].message
    );
}
