// Responsibility: Proof of T4.4 — the role/label/tab_index grammar resolves onto the group def.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::a11y::Role;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_elements_macros::view;

#[test]
fn the_grammar_resolves_role_label_and_tab_index_onto_the_def() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("a11y", || {
        view! {
            <g role="button" label="Close dialog" tab-index={0} />
        }
        .into_def()
    });

    let a11y = &def.accessibility;
    assert_eq!(a11y.role, Some(Role::Button), "role= landed on the def");
    assert_eq!(a11y.label.as_deref(), Some("Close dialog"));
    assert_eq!(a11y.tab_index, Some(0));
}

#[test]
fn every_declared_role_spells_through_the_grammar() {
    // The grammar path itself: the same lowering `view!` resolves
    // `role="..."` through, called with each spelling verbatim.
    assert_eq!(crate::g::syntax::role::__prop!("button"), Role::Button);
    assert_eq!(crate::g::syntax::role::__prop!("text_input"), Role::TextInput);
    assert_eq!(crate::g::syntax::role::__prop!("checkbox"), Role::Checkbox);
    assert_eq!(crate::g::syntax::role::__prop!("radio"), Role::RadioButton);
    assert_eq!(crate::g::syntax::role::__prop!("link"), Role::Link);
    assert_eq!(crate::g::syntax::role::__prop!("image"), Role::Image);
    assert_eq!(crate::g::syntax::role::__prop!("static_text"), Role::StaticText);
    assert_eq!(crate::g::syntax::role::__prop!("toggle"), Role::Toggle);
}

#[test]
fn an_unlabelled_box_declares_nothing() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let def = cx.enter_keyed("plain", || {
        view! { <g w=40.0 h=40.0 /> }.into_def()
    });
    assert!(def.accessibility.is_empty(), "no props, no declaration");
}
