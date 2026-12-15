// Responsibility: proof that `@name={value}` is a write into the element's own axes handle —
// the bit its own condition reads, and the bit the router later withdraws.

//! An override is not a call-site copy of the value: `@hovered={true}` writes the handle the
//! element carries, so `if @hovered` on the same tag, the router and a tool all read one mask.
//! Because it is the instance's state and not a latched flag, the router can still withdraw it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_primitives_macros::view;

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

#[test]
fn an_override_writes_the_mask_the_router_owns() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));

    let root = cx.enter_keyed("root", || {
        view! {
            <g w=200.0 h=200.0 @hovered={true} if @hovered { fill=0xFF0000 } />
        }
        .into_element()
    });

    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        1,
        "the override wrote the handle before the box was built, so the arm resolved"
    );

    // One mask, one owner: the write landed in the state the router writes, so a real hover that
    // then leaves the box withdraws what the override seeded.
    engine.queue_pointer_move(100.0, 100.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(compiled_materials(&engine), 1, "still hovered");

    engine.queue_pointer_move(500.0, 500.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        0,
        "the router withdrew the bit the override seeded"
    );
}

#[test]
fn a_literal_override_needs_no_annotation() {
    // The write names its type (`IntoProp::<bool>`), so a bare literal needs no turbofish at the
    // call site — and `false` is a write too, not an absence.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));

    let root = cx.enter_keyed("root", || {
        view! {
            <g w=200.0 h=200.0 @pressed={true} if @pressed { fill=0x00FF00 } />
        }
        .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        1,
        "a literal override infers `bool`"
    );

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || {
        view! {
            <g w=200.0 h=200.0 @pressed={false} if @pressed { fill=0x00FF00 } />
        }
        .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        0,
        "a `false` override writes the bit clear"
    );
}
