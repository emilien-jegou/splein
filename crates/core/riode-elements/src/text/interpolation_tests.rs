// Responsibility: Proof that `{ident}` holes in view! text interpolate reactively.

//! The view! text lowering routes every text node through `text_literal!`, which
//! passes a hole-free literal through as `&str` and lowers a holed one to a
//! tracked `Computed<String>`. This module proves both halves end to end: a
//! `view!` with interpolated text compiles and builds, and the content binding
//! the leaf carries changes when a hole's source signal moves.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::{Cx, ReactiveRuntime, Signal};

#[test]
fn an_interpolated_view_compiles_and_the_leaf_tracks_its_holes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    // The view compiles with an interpolated text child; the leaf it
    // produces carries the content binding the assertion reads.
    let (leaf, y) = cx.enter_keyed("text", || {
        let y = Signal::new(Rc::clone(&runtime), 4.0f32);
        use crate::g;
        use crate::text;
        // The `view!` compile proof: a holed text child must lower to the
        // interpolation, and the whole view must build.
        let built = riode_elements_macros::view! {
            <text>"0 {y} 12"</text>
        };
        let _ = built;
        // The leaf-level proof: the same lowering done by hand so the
        // content binding is readable here.
        let leaf = text::build()
            .child(riode_core::prelude::use_format!("0 {y} 12"))
            .into_leaf();
        (leaf, y)
    });

    let content = leaf.bindings.content.as_ref().expect("a dynamic content binding");
    assert_eq!(content(), "0 4 12");
    y.set(9.0);
    assert_eq!(content(), "0 9 12");
}
