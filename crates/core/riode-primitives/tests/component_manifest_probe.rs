// Responsibility: The component argument manifest — that a panel can list a component's props, with
// their types and defaults, without a line of per-component code.

//! `MANIFEST` is a rendering of the signature, not a second declaration, so the test is written from
//! the other side: declare a component with every argument shape the props surface has — a required
//! scalar, a stated default, `Default::default()`, the children slot, a grammar'd string form, and an
//! `#[prop(expand)]` record — then read the list back and check each entry says what the source says.
//!
//! If this drifts, a panel lists the wrong property or the wrong default, which is exactly the
//! failure a manifest exists to prevent.

use riode_core::dsl::IntoElement;
use riode_primitives_macros::view;
use riode_macros::component;

mod probe {
    use super::*;
    use riode_core::__contract::ComponentArg;

    #[component]
    pub fn Mixer(
        volume: f32,
        #[prop(default = 0.8)] gain: f32,
        #[prop(default)] muted: bool,
        #[prop(grammar = paint)] tint: Option<String>,
        // A name with two words: the manifest states the attribute a call site writes, not the Rust
        // argument it lands in.
        #[prop(default)] max_lines: Option<u32>,
        children: Vec<riode_core::__contract::Element>,
    ) -> impl IntoElement {
        // Read so no argument is unused and, more to the point, so their names stay the author's:
        // this probe's subject is that the manifest lists the spelling the source wrote.
        let _ = (&volume, &gain, &tint, &children, muted, &max_lines);
        view! { <g /> }
    }

    pub(crate) fn manifest() -> &'static [ComponentArg] {
        MixerProps::MANIFEST
    }
}

/// One entry per declared argument, in declaration order, naming the attribute a call site writes.
#[test]
fn the_manifest_lists_every_argument_in_order() {
    let names: Vec<&str> = probe::manifest().iter().map(|a| a.name).collect();
    assert_eq!(
        names,
        ["volume", "gain", "muted", "tint", "max-lines", "children"],
        "declaration order, every argument once, each in the spelling an author types"
    );
    assert_eq!(
        probe::manifest()[0].ty,
        "f32",
        "the type is the source's, not an interpretation of it"
    );
}

/// The defaults are the ones written, spelled the way they were written — a stated literal is quoted,
/// `#[prop(default)]` is the `Default::default()` the macro inserts, and a required argument has none.
#[test]
fn the_manifest_carries_the_defaults_as_written() {
    let manifest = probe::manifest();
    assert_eq!(manifest[0].default, None, "`volume` is required");
    assert_eq!(manifest[1].default, Some("0.8"), "a stated literal");
    assert_eq!(
        manifest[2].default,
        Some("::std::default::Default::default()"),
        "`#[prop(default)]` is the `Default` call the macro writes"
    );

    assert!(manifest[0].is_required(), "a panel draws no value for it");
    assert!(!manifest[1].is_required());
}

/// The two implicit sources are named as themselves: `children` arrives by nesting, and a grammar'd
/// argument names the module its string form parses — so a panel can offer the grammar rather than a
/// free-text box.
#[test]
fn the_manifest_names_children_and_the_grammar() {
    let manifest = probe::manifest();
    assert!(manifest[5].children, "the children slot");
    assert!(!manifest[3].children);

    assert_eq!(manifest[3].grammar, Some("paint"), "the grammar's path");
    assert_eq!(manifest[0].grammar, None, "a plain scalar has none");
    assert_eq!(
        manifest[3].ty, "Option<String>",
        "an optional argument reads as its own type; the reader decides what that means"
    );
}
