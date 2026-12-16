// Responsibility: Proof that a `<vec>`'s colour and stroke follow a signal, like every other
// painted surface.

//! A `<g fill={tone}>` is a binding; a `<vec fill={tone}>` used to be a trait error, because the
//! path's colour was a value the leaf read once. A path is a leaf like a text run is, and a text
//! run's typography has been live since the text work: the config is a plain struct, the element
//! keeps the writes whose value is not yet known, and one paint binding restates the config on the
//! paint drain. The vector now does the same, so a themed icon recolours without a rebuild.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::{IntoElement, PrimitiveBuilder as _};
use riode_core::foundation::path::PathStroke;
use riode_core::foundation::Color;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::scene::SceneCommand;
use riode_primitives::vector as vec;
use riode_primitives_macros::view;

/// The fill of every path the compiled scene draws, in draw order — `None` for a shape the leaf
/// states no fill for, which is what `<vec>` without a colour is.
fn path_fills(engine: &Engine) -> Vec<Option<Color>> {
    let mut fills = Vec::new();
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::DrawPath { fill, .. } = command {
                fills.push(*fill);
            }
        }
    }
    fills
}

/// The stroke width of every path the compiled scene draws, in draw order.
fn path_strokes(engine: &Engine) -> Vec<Option<f32>> {
    let mut strokes = Vec::new();
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::DrawPath { stroke, .. } = command {
                strokes.push(stroke.map(|stroke| stroke.width));
            }
        }
    }
    strokes
}

/// One runtime, one path, one signal per half — and a frame already run.
struct Rig {
    engine: Engine,
    tone: Signal<Color>,
    stroke: Signal<Option<PathStroke>>,
}

/// The tree a themed icon is: a `d`, a box, and two values that may or may not be live.
fn rig(live_stroke: bool) -> Rig {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let tone = cx.enter(|| use_signal(Color::RED));
    let stroke = cx.enter(|| use_signal(Some(PathStroke::new(2.0, Color::WHITE))));
    let root: Element = cx.enter_keyed("root", || {
        if live_stroke {
            view! {
                <vec d="M 0 0 L 10 0 L 10 10 Z" w=20.0 h=20.0 fill={tone} stroke={stroke} />
            }
            .into_element()
        } else {
            view! {
                <vec d="M 0 0 L 10 0 L 10 10 Z" w=20.0 h=20.0 fill={tone} />
            }
            .into_element()
        }
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(40)
        .height(40)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    Rig {
        engine,
        tone,
        stroke,
    }
}

#[test]
fn a_vec_colour_follows_a_signal() {
    let mut rig = rig(false);
    assert_eq!(
        path_fills(&rig.engine),
        vec![Some(Color::RED)],
        "the path painted the colour it was built with"
    );

    rig.tone.set(Color::BLUE);
    rig.engine.advance(1.0 / 60.0);
    rig.engine.frame();
    assert_eq!(
        path_fills(&rig.engine),
        vec![Some(Color::BLUE)],
        "the write reached the path without a rebuild"
    );
}

#[test]
fn a_vec_stroke_follows_a_signal() {
    let mut rig = rig(true);
    assert_eq!(
        path_strokes(&rig.engine),
        vec![Some(2.0)],
        "the stroke is the one the signal held"
    );

    rig.stroke.set(Some(PathStroke::new(6.0, Color::WHITE)));
    rig.engine.advance(1.0 / 60.0);
    rig.engine.frame();
    assert_eq!(
        path_strokes(&rig.engine),
        vec![Some(6.0)],
        "the stroke width followed the signal"
    );

    rig.stroke.set(None);
    rig.engine.advance(1.0 / 60.0);
    rig.engine.frame();
    assert_eq!(
        path_strokes(&rig.engine),
        vec![None],
        "and a signal that says `None` removes it"
    );
}

/// A static `vec` installs no binding at all: nothing is read on the paint drain, so a static path
/// costs nothing for the feature existing.
#[test]
fn a_static_vec_installs_no_paint_binding() {
    let leaf = vec::build()
        .d("M 0 0 L 10 0 L 10 10 Z")
        .fill(0xFF3366)
        .stroke(PathStroke::new(2.0, Color::BLACK))
        .into_leaf();
    assert!(
        leaf.bindings.primitive_paint.is_none(),
        "a value states itself once; only a producer needs a drain"
    );
    assert!(!leaf.paint_dynamic, "and it asks for no paint subscriber");
}

/// The same leaf, live: one binding, and the paint domain is what re-stamps it.
#[test]
fn a_live_vec_installs_one_paint_binding() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let cx = Cx::new(Rc::clone(&runtime));
    let tone = cx.enter(|| use_signal(Color::RED));
    let leaf = vec::build()
        .d("M 0 0 L 10 0 L 10 10 Z")
        .fill(tone)
        .into_leaf();
    assert!(leaf.bindings.primitive_paint.is_some());
    assert!(leaf.paint_dynamic);
}
