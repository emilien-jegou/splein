// Responsibility: `use_format!` coverage — hole resolution, reactivity, spec passthrough.

use super::ambient_guard;
use super::hooks::Cx;
use super::signal::Signal;
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn template_recomputes_when_a_signal_hole_changes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let (shadow, y) = cx.enter(|| {
        let y = Signal::new(Rc::clone(&runtime), 4.0f32);
        let a = Signal::new(Rc::clone(&runtime), 0.5f32);
        let shadow = crate::prelude::use_format!("0 {y} 12 0 #000000{a:.2}");
        (shadow, y)
    });

    assert_eq!(shadow.get(), "0 4 12 0 #0000000.50");
    y.set(9.0);
    assert_eq!(shadow.get(), "0 9 12 0 #0000000.50");
}

#[test]
fn positional_holes_consume_trailing_arguments() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let label = cx.enter(|| {
        let count = Signal::new(Rc::clone(&runtime), 3u32);
        crate::prelude::use_format!("{} clicks", count)
    });

    assert_eq!(label.get(), "3 clicks");
}

#[test]
fn plain_values_and_literals_are_legal_holes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let out = cx.enter(|| crate::prelude::use_format!("{} of {}", 2, "rings"));
    assert_eq!(out.get(), "2 of rings");
}

#[test]
fn escaped_braces_render_as_literal_braces() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let out = cx.enter(|| crate::prelude::use_format!("{{literal}} {}", 7));
    assert_eq!(out.get(), "{literal} 7");
}

#[test]
fn trait_resolution_smoke() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let y = Signal::new(Rc::clone(&runtime), 4.0f32);
    let manual: Computed<String> = Computed::new(
        Rc::clone(&runtime),
        move || {
            use ::riode::reactive::fmt::FmtRead as _;
            format!("0 {} {}", (&y).fmt_read(), (&7).fmt_read())
        },
    );
    assert_eq!(manual.get(), "0 4 7");
}
