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
use riode_primitives::props::fill;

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
    for chunk in &engine.scene().chunks {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.materials
}

/// The axes handle of the first node that declares one.
fn declared_handle(engine: &Engine) -> (riode_core::dsl::axis::Axes, AxisBits) {
    engine.with_arena(|arena, root| {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if let Some(bits) = arena.get(id).state.input.axes.as_ref() {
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
