// Responsibility: Proves the namespace vocabulary — the split, the one normalization, and the
// member list an error names.

use super::{normalize, split, Namespace};

const ON: Namespace = Namespace {
    name: "on",
    members: &["click", "pointer-down"],
};

/// Both spellings of a member are one name, so a view may write the DOM's hyphen and the setter is
/// still the Rust method.
#[test]
fn kebab_and_snake_are_one_member() {
    assert_eq!(ON.resolve("pointer-down").as_deref(), Some("on_pointer_down"));
    assert_eq!(ON.resolve("pointer_down").as_deref(), Some("on_pointer_down"));
    assert_eq!(normalize("pointer-down"), "pointer_down");
}

/// A member the namespace does not own resolves to nothing, which is what lets the caller report a
/// typo instead of reaching a setter that does not exist.
#[test]
fn a_member_the_namespace_does_not_own_does_not_resolve() {
    assert_eq!(ON.resolve("pointer-pointer"), None);
    assert!(ON.owns("click"));
    assert!(!ON.owns("clik"));
}

/// The flattening is available whether or not the member is known: the element path needs a name to
/// hand the property lookup, which is what reports the typo at the site it was written.
#[test]
fn flattening_does_not_depend_on_membership() {
    assert_eq!(ON.flattened("pointer-down"), "on_pointer_down");
    assert_eq!(ON.flattened("clik"), "on_clik");
}

/// The error message carries the member list, one entry per word.
#[test]
fn the_member_list_is_the_message_fragment() {
    assert_eq!(ON.member_list(), "`click`, `pointer-down`");
}

/// A key splits at its one colon, and a key without one is a plain attribute.
#[test]
fn a_key_splits_at_its_colon() {
    assert_eq!(split("on:pointer-down"), Some(("on", "pointer-down")));
    assert_eq!(split("gap"), None);
    assert_eq!(split(":member"), None);
    assert_eq!(split("on:"), None);
}
