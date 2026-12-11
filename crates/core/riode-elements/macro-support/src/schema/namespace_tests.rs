// Responsibility: Proves the element vocabulary's namespaces — one member list per namespace, and
// the sentence an unknown name is refused with.

use riode_attribute_schema::GROUP_PROPERTIES;
use super::{is_namespaced, resolve, ON_MEMBERS};

/// A namespaced attribute's setter comes from its namespace, and the namespace owns the member.
#[test]
fn a_member_resolves_by_kebab_or_snake_name() {
    assert_eq!(resolve("on", "pointer-down").as_deref(), Ok("on_pointer_down"));
    assert_eq!(resolve("on", "pointer_down").as_deref(), Ok("on_pointer_down"));
}

/// The namespace is the whole list: `text` derives its members from the property table's rows, so
/// the table is not asked to carry a namespaced spelling of itself.
#[test]
fn a_table_derived_namespace_resolves_its_own_rows() {
    assert_eq!(resolve("text", "fs").as_deref(), Ok("text_fs"));
    assert_eq!(resolve("text", "color").as_deref(), Ok("text_color"));
}

/// A member the namespace does not own is refused, and the message names the members — a namespace
/// nobody can enumerate from the call site is a namespace whose typos are unexplained.
#[test]
fn an_unknown_member_is_refused_with_the_member_list() {
    let error = resolve("on", "clik").expect_err("a typo is refused");
    assert!(error.contains("`on:clik`"), "{error}");
    for member in ON_MEMBERS {
        assert!(error.contains(&format!("`{member}`")), "{error} misses {member}");
    }
}

/// A namespace that exists nowhere is refused, and the message names the ones that do.
#[test]
fn an_unknown_namespace_is_refused_with_the_known_list() {
    let error = resolve("elsewhere", "click").expect_err("no such namespace");
    assert!(error.contains("`elsewhere:`"), "{error}");
    assert!(error.contains("`on`") && error.contains("`text`"), "{error}");
}

/// The event names are the namespace's, and the property table carries no row for them — the list
/// exists once, which is what the drift test this replaces was holding together.
#[test]
fn the_property_table_carries_no_event_row() {
    let rows: Vec<&str> = GROUP_PROPERTIES
        .iter()
        .map(|property| property.name)
        .filter(|name| name.starts_with("on_"))
        .collect();
    assert!(rows.is_empty(), "the namespace owns these: {rows:?}");
}

/// A namespace is reached through its colon, and only through its colon.
///
/// The flat spelling (`on_pointer_down`) was the pre-namespace form. It is not recognised here at
/// all any more — a retired spelling is deleted, not deprecated — so this asserts the shape the
/// lowering pass relies on: `is_namespaced` is the whole test for "this key has a namespace".
#[test]
fn the_namespaced_spelling_is_the_only_one_that_has_a_namespace() {
    assert!(is_namespaced("on:pointer-down"));
    assert!(!is_namespaced("pointer-down"));
    assert!(
        !is_namespaced("on_pointer_down"),
        "`on_click=` is retired, not deprecated"
    );
}
