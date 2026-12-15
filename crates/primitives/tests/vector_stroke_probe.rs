// Responsibility: Proof that a stroke is writable in `view!` — `<vec stroke="2 #ff0000">` reaches the
// scene as a centred stroke of that width and that colour.

//! `VectorElement::stroke(width, colour)` took two arguments, and an attribute lowers to one, so the
//! stroke existed in builder code and nowhere a view could reach it — the vector page had to drop its
//! row rather than teach a spelling a compile would refuse. A stroke is one value; the pair was an
//! accident of the setter's arity. `"<width> <colour>"` is the attribute's spelling and `(width,
//! colour)` is the code one, both resolving through the same `From`.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Color, PathStroke};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::command::SceneCommand;
use riode_primitives::vec;
use riode_primitives_macros::view;

fn mounted(build: impl FnOnce() -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", build);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// The stroke the scene stamps on its one path, if it stamps one.
fn drawn_stroke(engine: &Engine) -> Option<PathStroke> {
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if let SceneCommand::DrawPath { stroke, .. } = command {
                return *stroke;
            }
        }
    }
    None
}

#[test]
fn a_stroke_is_written_as_one_value_in_a_view() {
    let engine = mounted(|| {
        view! {
            <vec d="M 0 0 L 100 0" stroke="2 #ff0000" />
        }
        .into_element()
    });
    let stroke = drawn_stroke(&engine).expect("the view's stroke reached the scene");
    assert_eq!(stroke.width, 2.0, "the width is the first word");
    assert_eq!(
        stroke.color,
        Color::from("#ff0000"),
        "and the colour is the second"
    );
}

#[test]
fn the_code_spellings_are_the_same_value() {
    // Three ways to say one stroke, and they have to agree: the tuple, the string, and the value.
    let from_pair: PathStroke = (3.0, Color::BLACK).into();
    let from_text: PathStroke = "3 #000000".into();
    let made = PathStroke::new(3.0, Color::BLACK);
    assert_eq!(from_pair, made, "a tuple is a stroke");
    assert_eq!(from_text, made, "a string is the same stroke");
}

#[test]
fn a_builder_stroke_still_takes_the_pair() {
    // The builder path an app already writes: `vec::build().stroke((2.0, Color::BLACK))`. The arity
    // changed, so this is the one call site shape that had to move — the page teaches the view form.
    let engine = mounted(|| {
        vec::build()
            .d("M 0 0 L 50 0")
            .stroke((2.0, Color::BLACK))
            .into_element()
    });
    let stroke = drawn_stroke(&engine).expect("the builder's stroke reached the scene");
    assert_eq!(stroke.width, 2.0);
    assert_eq!(stroke.color, Color::BLACK);
}

/// A dash written in a view reaches the scene, which is the fact `roadmap/stroke.md` called the
/// sharpest gap in the family: the geometry existed, and no `stroke=` value could ask for it.
///
/// The phase and the cap travel with it, because they are clauses of the same value rather than three
/// properties four grammars would have to agree about.
#[test]
fn a_dash_written_in_a_view_reaches_the_scene() {
    let engine = mounted(|| {
        view! {
            <vec d="M 0 0 L 100 0" stroke="1 #fff dash(4 2) offset(1) cap(round)" />
        }
        .into_element()
    });
    let stroke = drawn_stroke(&engine).expect("the view's stroke reached the scene");
    assert_eq!(
        stroke.pattern(),
        &[4.0, 2.0],
        "the dashes are the geometry's"
    );
    assert_eq!(stroke.offset, 1.0, "and the phase starts a unit in");
    assert_eq!(
        stroke.cap,
        riode_core::foundation::Cap::Round,
        "with round ends"
    );
    assert_eq!(stroke.color, Color::WHITE);
}
