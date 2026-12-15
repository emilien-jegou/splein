// Responsibility: Proves the inspector's pin — a keyed view's axis moves without a pointer, and the
// next frame paints what the condition says.
//
// This is the `devtools` gate in one file. The inspector can already *read* every axis; the item
// that added `Engine::pin_axis` owed the write, and the claim worth testing is not "a bit was set"
// but "the compiled frame changed" — a door that set a bit and skipped the dirty flag would pass the
// first assertion and fail the second, which is exactly the bug it was written to avoid.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::{DevAxis, Engine};
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_primitives_macros::view;

/// Counts the material stamps the compiled scene draws — one per resolved conditional fill.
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

/// A 200×200 box that paints only while `@hovered`, built and mounted.
fn engine_with_a_hover_arm() -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || {
        riode_core::dsl::IntoElement::into_element({
            view! {
                <g key="card" w=200.0 h=200.0
                    if @hovered { fill=0xFF0000 }
                />
            }
        })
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
    engine
}

#[test]
fn pinning_hovered_paints_the_arm_the_pointer_would_have_painted() {
    let mut engine = engine_with_a_hover_arm();
    assert_eq!(compiled_materials(&engine), 0, "nothing is hovered yet");

    assert!(
        engine.pin_axis("card", DevAxis::Hovered, true),
        "the key reaches a node that declares `hovered`"
    );
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        1,
        "the pinned bit marked the paint dirty and the arm compiled"
    );

    // The same door clears it: a preview that could pin but not unpin would be a trap.
    assert!(engine.pin_axis("card", DevAxis::Hovered, false));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        0,
        "clearing the bit withdrew the fill"
    );
}

/// A stale key answers `false` rather than panicking: a preview tool is handed keys by an inspector,
/// and the node behind one can be gone by the time the click lands. (The door's other miss — an axis
/// the node never declared — cannot be produced from `view!`, because `<g>` is the only element that
/// declares axes and it declares all five.)
#[test]
fn a_stale_key_answers_false() {
    let mut engine = engine_with_a_hover_arm();
    assert!(
        !engine.pin_axis("no-such-view", DevAxis::Hovered, true),
        "a key no node carries"
    );
    assert_eq!(compiled_materials(&engine), 0, "a stale key paints nothing");
}
