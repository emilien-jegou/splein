// Responsibility: Proof that a run's `blend` is read — `<text blend="multiply">` paints in a layer
// that lands with that mode, and a live mode re-composites instead of freezing at build.

//! `TextElement::blend` existed and wrote a field nothing read: `<text blend="multiply">` compiled,
//! painted normally, and no test could see the difference. A run has no box to hang a material on, so
//! the mode cannot be a glyph attribute — it makes the run paint into a layer of its own and that
//! layer land with the blend. The value therefore lives in the config (where an attribute, an arm and
//! a producer all write it) and is translated onto the leaf's paint bundle, which is the one field of
//! a node that says how its content composites.
//!
//! Three things are asserted, in the order they can break: `normal` asks for no layer at all, a
//! non-normal mode reaches a `BeginLayer` whose composite chain lands with that mode, and a mode that
//! comes from a signal follows it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{BlendMode, Chain};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::scene::command::SceneCommand;
use riode_primitives_macros::view;

/// The landing blend of every layer in the compiled scene, in paint order.
fn landing_blends(engine: &Engine) -> Vec<BlendMode> {
    let mut out = Vec::new();
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::BeginLayer { paint, .. } = command {
                let landing = paint
                    .composite
                    .as_ref()
                    .map_or(BlendMode::Normal, Chain::landing);
                out.push(landing);
            }
        }
    }
    out
}

fn mounted(build: impl FnOnce() -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", build);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(240)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

fn frame(engine: &mut Engine) {
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();
}

#[test]
fn a_normal_run_asks_for_no_layer() {
    let engine = mounted(|| {
        view! {
            <col w=240.0 h=120.0>
                <text fs=16 blend="normal">"plain"</text>
            </col>
        }
        .into_element()
    });
    assert!(
        landing_blends(&engine).is_empty(),
        "`normal` is the identity: a run that states it paints where it sits, with no layer to land"
    );
}

#[test]
fn a_stated_blend_lands_its_layer_with_that_mode() {
    let engine = mounted(|| {
        view! {
            <col w=240.0 h=120.0>
                <text fs=16 blend="multiply">"darken"</text>
            </col>
        }
        .into_element()
    });
    assert_eq!(
        landing_blends(&engine),
        vec![BlendMode::Multiply],
        "the run's layer lands with the mode it stated"
    );
}

#[test]
fn a_containers_runs_inherit_the_blend_it_states() {
    // The other door to the same value: `text:blend=` styles the runs the box owns, exactly as
    // `text:fs=` does, and the template it styles is what every run is built from.
    let engine = mounted(|| {
        view! {
            <g w=240.0 h=120.0 text:blend="multiply">
                "inherits"
            </g>
        }
        .into_element()
    });
    assert_eq!(
        landing_blends(&engine),
        vec![BlendMode::Multiply],
        "the run the container built carries the container's blend, not the run's default"
    );
}

#[test]
fn a_blended_run_lands_on_the_pass_its_box_paints_into() {
    // The claim the page will make, as far as code can make it: a multiplied run darkens what is
    // *under it in paint order*, not "the layer around it". The run opens a layer of its own, and the
    // box that holds it paints into the same pass, before it — so the run's landing blend composites
    // over the box's own surface instead of over an isolated copy of the subtree.
    //
    // What this cannot say is whether the pixels look right: the GPU's blend is the engine's business,
    // and a multiply over a solid is a frame the owner has to see.
    let engine = mounted(|| {
        view! {
            <g w=240.0 h=120.0 fill=0x204060>
                <text fs=16 blend="multiply">"ink"</text>
            </g>
        }
        .into_element()
    });
    let mut box_draw = None;
    let mut run_layer = None;
    for chunk in engine.scene().iter() {
        let mut surface = None;
        let mut layer = false;
        for command in chunk.commands.iter() {
            match command {
                SceneCommand::DrawSurface { rect, .. } => surface = Some(*rect),
                SceneCommand::BeginLayer { paint, .. } => {
                    layer = paint.composite.is_some();
                }
                _ => {}
            }
        }
        if layer {
            run_layer = Some(surface.is_some());
        }
        if surface.is_some() {
            box_draw = surface;
        }
    }
    assert!(
        box_draw.is_some(),
        "the box states a fill, so it paints a surface"
    );
    assert_eq!(
        run_layer,
        Some(true),
        "the run's layer is opened in the chunk that also paints the box's surface: one pass, in order"
    );
}

#[test]
fn a_producer_carries_the_mode_and_the_frame_follows_it() {
    // The live half: the mode is a producer, so the leaf keeps a paint binding and a drain
    // re-composites. Without the translation into `bindings.paint` the run would paint the mode it
    // was built with for the rest of its life.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let signal = Signal::new(Rc::clone(&runtime), BlendMode::Screen);
    let root = cx.enter_keyed("root", || {
        view! {
            <col w=240.0 h=120.0>
                <text fs=16 blend={signal}>"live"</text>
            </col>
        }
        .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(240)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    frame(&mut engine);
    assert_eq!(
        landing_blends(&engine),
        vec![BlendMode::Screen],
        "a producer states the mode the run was built with"
    );

    signal.set(BlendMode::Difference);
    frame(&mut engine);
    assert_eq!(
        landing_blends(&engine),
        vec![BlendMode::Difference],
        "and the paint binding follows it, with no rebuild"
    );

    signal.set(BlendMode::Normal);
    frame(&mut engine);
    assert!(
        landing_blends(&engine).is_empty(),
        "going back to the identity withdraws the layer instead of freezing the last mode"
    );
}
