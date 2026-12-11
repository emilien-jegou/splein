// Responsibility: A selection or caret fill is writable three ways — a colour string, a stage list,
// or a geometry producer — and the string is parsed while compiling.

//! The two slots are stage lists (`Chain`), and the schema has always claimed a string grammar for
//! them while the lowerer handed the literal straight to a setter that wants a `Chain`. The claim is
//! now true: a string names one stage, parsed by the colour grammar the `fill=` slot also reads, so
//! `selection-fill="#3355FF55"` carries its alpha and a typo is a build error rather than an
//! unpainted run.
//!
//! Three spellings, one field (`crates/core/riode-primitives/src/text/syntax.rs`):
//!
//! ```ignore
//! <text selection-fill="#3355FF55" />              // a colour: one solid stage
//! <text selection-fill={[Solid::new(0x3355FF)]} /> // a stage list
//! <text selection-fill={|geo: &Geo| …} />          // a stage the geometry shapes
//! ```

use riode_core::foundation::{Chain, Color, Geo, Pass, Solid};
use riode_primitives::group::group;
use riode_primitives::text;

/// The grammar's answer for one written value: this is what `selection-fill="…"` lowers to.
macro_rules! chain {
    ($value:literal) => {{
        let chain: Chain = riode_primitives::__riode_text_selection_fill_prop!($value);
        chain
    }};
}

#[test]
fn a_colour_string_is_one_solid_stage() {
    let fill = chain!("#3355FF55");

    assert_eq!(fill.passes.len(), 1, "one written colour is one stage");
    assert_eq!(
        fill.passes[0].param_lanes(),
        Solid::new(Color::hex(0x3355FF)).param_lanes(),
        "and that stage carries the colour"
    );
}

#[test]
fn a_named_colour_and_a_caret_read_the_same_grammar() {
    let selection = chain!("white");
    let caret: Chain = riode_primitives::__riode_text_caret_fill_prop!("#00000000");

    assert_eq!(selection.passes.len(), 1);
    assert_eq!(caret.passes.len(), 1);
}

#[test]
fn the_two_slots_land_on_the_run_and_on_its_template() {
    // The leaf states its own selection material…
    let leaf = text("x")
        .selectable(true)
        .selection_fill(chain!("#3355FF55"))
        .caret_fill(chain!("red"));
    let config = leaf.resolved_config();
    assert_eq!(
        config.selection_fill.as_ref().map(|chain| chain.passes.len()),
        Some(1)
    );
    assert_eq!(config.caret_fill.as_ref().map(|chain| chain.passes.len()), Some(1));

    // …and a container states it for the anonymous runs it owns, through the same row.
    let container = group().text_selection_fill(chain!("#3355FF55"));
    let _ = riode_core::dsl::IntoElement::into_element(container);
}

#[test]
fn a_stage_list_and_a_producer_are_the_same_field() {
    let list: Chain = Chain::collect([Solid::new(0x3355FF)]);
    let produced: Chain = Chain::from(riode_core::foundation::GeoFn(|_geo: &Geo| {
        Solid::new(0x3355FF)
    }));

    assert_eq!(list.passes.len(), 1);
    assert_eq!(produced.passes.len(), 1);

    let leaf = text("x").selection_fill(list);
    assert_eq!(
        leaf.resolved_config()
            .selection_fill
            .as_ref()
            .map(|chain| chain.passes.len()),
        Some(1)
    );
}
