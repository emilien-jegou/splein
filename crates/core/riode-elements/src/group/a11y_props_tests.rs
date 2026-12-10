// Responsibility: Proof of T4.4 — the role/label/tab_index grammar resolves onto the group def.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::a11y::{ControlState, Role};
use riode_core::dsl::element::IntoElement;
use riode_core::dsl::group_def::GroupDef;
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

/// A disabled box refuses hits and focus; it must also be announced as unavailable, and the record
/// must not depend on the author remembering a second declaration.
#[test]
fn a_disabled_box_is_announced_as_disabled() {
    let def = built(|group| group.disabled(true));
    assert!(def.accessibility.state.disabled);
    assert!(
        !def.accessibility.is_empty(),
        "the box is announced at all, for a reason a reader cares about"
    );
}

/// The mirror: a box nobody disabled says nothing about being disabled. `disabled: false` on every
/// box would be noise, since the field is a flag rather than an option.
#[test]
fn an_enabled_box_says_nothing_about_being_disabled() {
    let def = built(|group| group.role(Role::Button).label("Save"));
    assert!(!def.accessibility.state.disabled);
    assert_eq!(def.accessibility.state.selected, None);
}

/// Selection is stated one way: a selected box latches the axis bit *and* the record, from the same
/// call, so what a reader hears and what an `if @selected` arm draws cannot drift.
#[test]
fn a_selected_box_is_announced_as_selected() {
    let def = built(|group| group.selected(true));
    assert_eq!(def.accessibility.state.selected, Some(true));
}

/// The states a box does not otherwise hold are declared on the record itself: a checkbox is checked,
/// a disclosure expanded, a field carries a value — none of these has a behavioural field to fold.
#[test]
fn the_declared_state_reaches_the_def() {
    let def = built(|group| {
        group
            .role(Role::Checkbox)
            .label("Share")
            .checked(true)
            .expanded(false)
            .value("on")
    });

    let state = &def.accessibility.state;
    assert_eq!(state.checked, Some(true));
    assert_eq!(state.expanded, Some(false));
    assert_eq!(state.value.as_deref(), Some("on"));
}

/// `control_state` is the whole record at once, for a control whose state comes from data.
#[test]
fn a_whole_declared_state_reaches_the_def() {
    let declared = ControlState {
        disabled: true,
        checked: Some(false),
        selected: Some(true),
        expanded: Some(true),
        value: Some("42".into()),
    };
    let def = built(|group| group.control_state(declared.clone()));
    assert_eq!(def.accessibility.state, declared);
}

/// Builds one group under an ambient runtime and hands back the def, so each probe reads only the
/// declaration it is about.
fn built(
    declare: impl FnOnce(crate::group::GroupElement) -> crate::group::GroupElement,
) -> GroupDef {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = riode_core::reactive::ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("a11y-state", || {
        declare(crate::group::GroupElement::default()).into_def()
    })
}
