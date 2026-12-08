// Responsibility: End-to-end proof of the axes condition loop — `if @hovered`
// on a `<g>` reads the tag's own axes handle, the router writes that handle,
// and the flip re-resolves the conditional fill.

//! The full T5.8 loop in one scene: build → mount → hover → the conditional
//! fill appears; unhover → it disappears. No exposed attribute, no signal —
//! the state is the router's.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::AxisBits;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink};
use riode_elements_macros::view;

/// Counts the material stamps the compiled scene draws.
struct MaterialProbe {
    materials: usize,
}

impl SceneSink for MaterialProbe {
    fn push_clip(&mut self, _clip: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {
        self.materials += 1;
    }
    fn glyphs(&mut self, _g: &PlacedGlyphs) {}
    fn image(&mut self, _i: &PlacedImage) {}
}

fn compiled_materials(engine: &Engine) -> usize {
    let mut probe = MaterialProbe { materials: 0 };
    for chunk in engine.scene().iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.materials
}

/// The axes handle of the first node that declares one.
fn declared_handle(engine: &Engine) -> (riode_core::dsl::axis::Axes, AxisBits) {
    engine.with_arena(|arena, root| {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if let Some(bits) = arena.axes_of(id) {
                return (bits.handle.clone(), AxisBits {
                    handle: riode_core::dsl::axis::Axes::new(),
                    hovered: bits.hovered,
                    pressed: bits.pressed,
                    focused: bits.focused,
                    disabled: bits.disabled,
                    selected: bits.selected,
                });
            }
            stack.extend(arena.children(id));
        }
        panic!("no node in the scene declares axes");
    })
}

/// The width of the leaf that declares axes — the box the condition is written on, not the
/// container that happens to declare the same five.
fn declared_width(engine: &Engine) -> f32 {
    engine.with_arena(|arena, root| {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let children = arena.children(id);
            if arena.axes_of(id).is_some() && children.is_empty() {
                return arena.get(id).resolved_rect.width;
            }
            stack.extend(children);
        }
        panic!("no leaf in the scene declares axes");
    })
}

#[test]
fn a_measure_class_condition_relayouts_on_hover() {
    // `if @hovered { w=320 }` used to compile and freeze: the write marked `PAINT`, and a
    // paint-class subscriber never re-resolves a width. The write now names the *fact* (the node's
    // interaction state changed) and each binding's own flags pick the domain, so a hover that
    // reaches a measure binding re-measures the box.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || riode_core::dsl::IntoElement::into_element({
        view! {
            <col w=400.0 h=400.0>
                <g w=200.0 h=50.0
                    if @hovered { w=320.0 }
                />
            </col>
        }
    }));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 400);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(declared_width(&engine), 200.0, "the base width holds while unhovered");

    engine.queue_pointer_move(100.0, 20.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        declared_width(&engine),
        320.0,
        "the hovered width reached layout, not just the paint class"
    );

    engine.queue_pointer_move(700.0, 700.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(declared_width(&engine), 200.0, "unhovering restores the base width");
}

#[test]
fn hovering_the_box_resolves_its_axis_conditioned_fill() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || riode_core::dsl::IntoElement::into_element({
        view! {
            <g w=200.0 h=200.0
                if @hovered { fill=0xFF0000 }
            />
        }
    }));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    // Nothing hovered: the conditional fill is absent.
    assert_eq!(
        compiled_materials(&engine),
        0,
        "an unhovered box paints no fill"
    );

    let (handle, bits) = declared_handle(&engine);
    assert_ne!(bits.hovered, AxisBits::UNDECLARED);

    engine.queue_pointer_move(100.0, 100.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(handle.has(bits.hovered), "the router wrote the hovered bit");
    assert_eq!(
        compiled_materials(&engine),
        1,
        "the hovered fill resolved and compiled"
    );

    engine.queue_pointer_move(500.0, 500.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(!handle.has(bits.hovered), "unhover cleared the bit");
    assert_eq!(
        compiled_materials(&engine),
        0,
        "the conditional fill withdrew"
    );
}

#[test]
fn selected_latches_through_the_prop_and_resolves_the_arm() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || riode_core::dsl::IntoElement::into_element({
        view! {
            <g w=200.0 h=200.0 selected=true
                if @selected { fill=0x6366F1 }
            />
        }
    }));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let (handle, bits) = declared_handle(&engine);
    assert_ne!(bits.selected, AxisBits::UNDECLARED, "`@selected` resolves on a plain group");
    assert!(handle.has(bits.selected), "the prop latched the selected bit at reconcile");
    assert_eq!(
        compiled_materials(&engine),
        1,
        "the `if @selected` fill resolved on the latched bit"
    );

    // A box that does not ask for selection carries no bit and no fill.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || riode_core::dsl::IntoElement::into_element({
        view! {
            <g w=200.0 h=200.0
                if @selected { fill=0x6366F1 }
            />
        }
    }));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let (plain_handle, _) = declared_handle(&engine);
    assert!(!plain_handle.has(bits.selected), "an unselected box carries no bit");
    assert_eq!(
        compiled_materials(&engine),
        0,
        "an unselected box paints no conditional fill"
    );
}

/// A condition may state the axis itself — the one flow word a `<g>` still answers under `if`.
///
/// The direction a box flows is the tag's, so `<g col>` is refused; but when *the condition
/// names the axis*, the axis is the arm's rather than a second declaration, and
/// `<g if @hovered { col }>` is accepted. It is the spelling `02Group.mdx` teaches, so it is
/// pinned here rather than only in prose.
#[test]
fn a_condition_may_state_the_axis() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let _root = cx.enter_keyed("root", || {
        riode_core::dsl::IntoElement::into_element(view! {
            <g w=200.0 h=200.0
                if @hovered { col }
            />
        })
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), _root, 200, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    // Building is the assertion: the arm is accepted, and the box it runs on declares the axis
    // its condition reads.
    let (_handle, bits) = declared_handle(&engine);
    assert_ne!(
        bits.hovered,
        AxisBits::UNDECLARED,
        "the axis the arm states is the tag's own"
    );
}
