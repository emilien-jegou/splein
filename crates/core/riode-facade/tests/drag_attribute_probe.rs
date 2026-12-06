// Responsibility: Proof that `drag="…"` on the box is `drag!("…").bind()` attached — one spec, one
// wiring — and that the literal is checked while compiling.

use std::cell::RefCell;
use std::rc::Rc;

use riode::prelude::*;
use riode::reactive::{ambient_guard, Cx, ReactiveRuntime};

/// Builds `f` inside a component scope, since a drag spec claims signal slots when it binds.
fn built<T>(f: impl FnOnce() -> T) -> T {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("drag", f)
}

/// The two spellings lower through one parser, so they are one spec.
#[test]
fn the_attribute_and_the_macro_are_one_spec() {
    let via_attribute: DragSpec = riode::group::syntax::drag::__prop!("x snap=0,110,220 elastic=0.15 momentum");
    let via_macro = drag!("x snap=0,110,220 elastic=0.15 momentum");

    assert_eq!(via_attribute, via_macro);
    assert_eq!(via_attribute.snap, vec![0.0, 110.0, 220.0]);
    assert!(via_attribute.momentum);
}

/// And one wiring: the setter is the attach path, so both routes claim the same three drag slots
/// on the box. `drag=` is not a second mechanism, it is a second spelling.
#[test]
fn the_setter_wires_what_attach_wires() {
    let (declared, attached, plain) = built(|| {
        let declared = group::build().drag(drag!("x snap=0,110,220")).into_def();
        let attached = group::build().attach(drag!("x snap=0,110,220").bind()).into_def();
        let plain = group::build().into_def();
        (declared, attached, plain)
    });

    assert!(declared.handlers.handles_drag(), "`drag=` claims the gesture");
    assert!(attached.handlers.handles_drag(), "`attach=` claims the gesture");
    assert!(
        !plain.handlers.handles_drag(),
        "a box with neither owns no drag"
    );
}

/// Both spellings build the box: the literal is parsed while compiling, and a value — a spec built
/// from live data — reaches the same setter, which is why the prop is `BUILTIN | LITERAL` and not a
/// literal-only grammar.
#[test]
fn both_spellings_build_the_box() {
    let (literal, from_value) = built(|| {
        let literal = view! { <g w=220 h=36 drag="x snap=0,110,220 momentum" /> };
        let from_value = view! { <g w=220 h=36 drag={drag!("x snap=0,110,220 momentum")} /> };
        (literal.into_def(), from_value.into_def())
    });

    assert!(literal.handlers.handles_drag(), "the literal claims the gesture");
    assert!(from_value.handlers.handles_drag(), "and so does the value");
}
