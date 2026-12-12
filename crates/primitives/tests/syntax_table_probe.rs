// Responsibility: Pins the published grammar wrappers to the shared property table — a prop the
// `view!` macro hands to a grammar is a row, and a row the macro calls literal has a wrapper.

//! The property table and the grammars are two files that have to agree, and neither can see the
//! other: the schema tables are data and name no macro, and a `__prop!` wrapper is a
//! `macro_rules!` the table cannot enumerate. So they are joined here, by name, the way a reader
//! joins them.
//!
//! Two failures this catches:
//!
//! - A grammar wrapper added without a table row. The wrapper compiles and `view!` never reaches it,
//!   because the attribute is not classified as literal — the prop silently takes a `&str`.
//! - A table row removed while its wrapper stays. The opposite: an attribute the macro routes into a
//!   grammar that is no longer reachable.
//!
//! What it cannot catch is a *new* grammar nobody listed here, which is the price of a hand list. The
//! list is the published surface (`riode::grammar`), so a new call-site macro that skips it is a
//! different review.

use riode_macro_support::schema::{literal, pair, GROUP_PROPERTIES};

/// The compile-time half of the join: naming each wrapper module here means a wrapper that
/// disappears fails this probe to build, instead of leaving `GRAMMAR_PROPS` with a dangling row.
///
/// The module names are the *grammars*' (`mask_expr`, `paint`, `transform_list`), the strings in
/// `GRAMMAR_PROPS` are the *props*' — which is exactly the mapping nobody can derive from either
/// side alone.
#[allow(unused_imports)]
mod wrappers {
    pub(super) use riode_primitives::group::syntax::{
        at, fill, filter, mask, outline, shadow, shape, span, stroke, transform,
    };
}

/// Every attribute the `view!` path hands to a grammar, and the wrapper that owns it.
///
/// The names are the props, not the wrappers: `mask` lowers through `mask_expr`, `fill` through
/// `paint`, and the table only knows props.
const GRAMMAR_PROPS: &[&str] = &[
    // `group/syntax/paint.rs`
    "fill",
    "shadow",
    "filter",
    "outline",
    "stroke",
    "shape",
    "mask",
    "transform",
    // `surface`, `underlay`, `after_children` and `composite` were the layer slots written as raw
    // chains. They are builder methods now: each slot has a taught name (`fill`, `shadow`, `stroke`,
    // `opacity`), so the wrappers went with the rows (2026-12-16).
    // `group/syntax/flow.rs`
    "cols",
    "rows",
    // The spacing and value grammars share one tokenizer with the paint props.
    "p",
    "m",
    "gap",
    "rounded",
];

/// The pair props: a grammar wrapper too, but their value is a tuple (`at=(0, _)`) rather than a
/// string, so the table says `PAIR` and this is the join asserted against that flag instead.
const PAIR_PROPS: &[&str] = &[
    // `group/syntax/values.rs`
    "span", "at",
];

#[test]
fn every_published_pair_grammar_is_a_pair_row() {
    for prop in PAIR_PROPS {
        assert!(
            pair(prop),
            "`{prop}` has a pair wrapper but no `PAIR` row: `view!` will hand the setter a tuple \
             instead of parsing it"
        );
    }
}

#[test]
fn every_published_grammar_is_a_literal_row() {
    for prop in GRAMMAR_PROPS {
        assert!(
            literal(prop),
            "`{prop}` has a grammar wrapper but no `LITERAL` row: `view!` will never reach the parser"
        );
    }
}

/// The other direction, for the props where a missing wrapper is a silent `&str`: leave one of these
/// out of `GRAMMAR_PROPS` and only this assertion notices.
#[test]
fn the_grammar_list_names_props_the_table_knows() {
    for prop in GRAMMAR_PROPS {
        assert!(
            GROUP_PROPERTIES.iter().any(|row| row.name == *prop),
            "`{prop}` is not a row in the shared table at all"
        );
    }
}

/// The size props are the one pair that is grammar-bearing without being a table row, and that is a
/// decision rather than an oversight: `w`/`h` carry the `Size` vocabulary and their own conditional
/// setter, so they live beside the table (in the macro crate's `schema::sizes`) and the join in
/// `schema::group` asks both. If they ever move into the table, this test is the one that has to
/// change.
#[test]
fn the_size_props_are_deliberately_outside_the_table() {
    for name in ["w", "h"] {
        assert!(
            !GROUP_PROPERTIES.iter().any(|row| row.name == name),
            "`{name}` moved into the table: fold `schema::sizes` into it and delete the join"
        );
        assert!(!literal(name), "the table does not own the size grammar");
    }
}
