// Responsibility: Proof that a composed prop keeps a context read's *node* — `Prop::when` over a
// `Ctx<T>` resolves against the box that owns the slot, not against whoever asked.

//! `Prop::when` and `Prop::combine` collapse their operands into one `Dynamic` closure, and a
//! context read is the one variant that must resolve against a node. The question this pins is
//! whether composing throws that property away: the closure still calls the marker's `resolve`,
//! which reads the *ambient* node evaluation, and the drain enters the node whose binding it is
//! running. So the composed read answers the provider of the box it was written on, and a nearer
//! provider wins over a further one — the two facts that would break if composition snapped the
//! read to the wrong node.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::context::{Ctx, Data};
use riode_core::reactive::prop::Prop;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::incidents;
use riode_core::runtime::Engine;
use riode_core::tree::NodeId;
use riode_primitives::group::group;

const WIDTH: Ctx<f32> = Ctx::new();

fn mounted(build: impl FnOnce(&Cx) -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build(&cx));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(400)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// The width of the only leaf in the scene, as layout resolved it.
fn leaf_width(engine: &Engine) -> f32 {
    engine.with_arena(|arena, root| {
        let mut stack = vec![root];
        let mut found: Option<NodeId> = None;
        while let Some(id) = stack.pop() {
            let children = arena.children(id);
            if children.is_empty() {
                found = Some(id);
            }
            stack.extend(children);
        }
        arena.get(found.expect("a leaf")).resolved_rect.width
    })
}

#[test]
fn a_composed_context_read_resolves_against_its_own_node() {
    // Two providers, the nearer one inside: 10.0 outside and 100.0 in. The slot is the *outer*
    // value composed with an arm that never holds, so the base is what answers — and the base is a
    // context read that composition turned into a closure.
    let engine = mounted(|cx: &Cx| {
        let outer = Data::live(cx.signal(10.0_f32));
        let inner = Data::live(cx.signal(100.0_f32));
        IntoElement::into_element(
            group().provider(outer).child(
                group().provider(inner).child(
                    group()
                        .w(Prop::<f32>::from(WIDTH.clone()).when(|| false, 999.0_f32))
                        .h(20.0),
                ),
            ),
        )
    });
    let found = incidents();
    assert!(
        found.is_empty(),
        "a composed read found its provider: nothing was reported — {found:?}"
    );
    assert_eq!(
        leaf_width(&engine),
        100.0,
        "the nearer provider answered a read that composition had turned into a closure"
    );
}

#[test]
fn the_arm_still_wins_over_the_context_read() {
    let engine = mounted(|cx: &Cx| {
        let outer = Data::live(cx.signal(10.0_f32));
        IntoElement::into_element(
            group().provider(outer).child(
                group()
                    .w(Prop::<f32>::from(WIDTH.clone()).when(|| true, 42.0_f32))
                    .h(20.0),
            ),
        )
    });
    assert_eq!(
        leaf_width(&engine),
        42.0,
        "an arm that holds states its value, context read or not"
    );
}
