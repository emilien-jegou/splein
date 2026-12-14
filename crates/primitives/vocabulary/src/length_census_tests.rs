// Responsibility: The census gate — every measurable property has a recorded representation, and
// what the record says about a property is what its vocabulary row says.

//! The census is prose a person reads (`roadmap/length-capability.md`, the table between the two
//! markers), and the table a machine reads is the vocabulary's own rows. Two statements of one
//! census, so this module compares them: a property that measures something and is not recorded is a
//! migration nobody sized, and a record for a property that measures nothing is a table describing a
//! DSL we do not have.
//!
//! The file is `include_str!` rather than a path read at run time because a census that ships as a
//! broken path is a census that silently passes. It is a *temporary* gate: the table moves to
//! `documentation/40PropReference` when the migration lands item 3, and this module closes with the
//! roadmap file it guards.

use super::{extent, Extent, GROUP_PROPERTIES};

/// The roadmap as it is in the tree, so the record and the code cannot part.
const ROADMAP: &str = include_str!("../../../../roadmap/length-capability.md");

/// Props that measure a length and are deliberately not rows, with the domain they are in.
///
/// `w`/`h` are the size vocabulary (`sizes.rs`): every tag speaks them, so a row would be a name the
/// table says no container owns, and their value is a `Sizing` rather than one number. The four
/// refinements used to be here too; they are rows now, which is what lets `min-w="120pt"` reach a
/// grammar at all.
const NOT_ROWS: &[(&str, Extent)] = &[("w", Extent::Allocation), ("h", Extent::Allocation)];

/// The rows of the census table, between the two markers that fence it from the rest of the file.
///
/// A pair of `(name, extent)`, because the record is two facts and a gate that checked only the name
/// would let the domain column rot.
fn recorded() -> Vec<(String, String)> {
    const BEGIN: &str = "<!-- BEGIN CENSUS -->";
    const END: &str = "<!-- END CENSUS -->";
    let body = ROADMAP
        .split_once(BEGIN)
        .and_then(|(_, rest)| rest.split_once(END))
        .map(|(body, _)| body)
        .expect("the roadmap has a fenced census table");
    body.lines()
        .filter(|line| line.starts_with("| `"))
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').collect();
            // `| name | stored as | extent |` splits into the empty lead, three cells and the tail.
            let name = cells.get(1)?.trim().trim_matches('`');
            let domain = cells.get(3)?.trim();
            Some((name.to_owned(), domain.to_owned()))
        })
        .collect()
}

/// The census as the code states it: one spelling per property.
fn expected() -> Vec<(String, Extent)> {
    let rows = GROUP_PROPERTIES
        .iter()
        .filter(|property| property.extent.measures())
        .map(|property| (property.name.replace('_', "-"), property.extent));
    let extras = NOT_ROWS.iter().map(|(name, domain)| ((*name).to_owned(), *domain));
    rows.chain(extras).collect()
}

/// The gate the item asks for: the record and the rows are the same census.
#[test]
fn every_measurable_property_is_recorded() {
    let mut names: Vec<String> = recorded().into_iter().map(|(name, _)| name).collect();
    let mut expected: Vec<String> = expected().into_iter().map(|(name, _)| name).collect();
    names.sort();
    expected.sort();

    let unrecorded: Vec<&String> = expected.iter().filter(|name| !names.contains(name)).collect();
    let phantom: Vec<&String> = names.iter().filter(|name| !expected.contains(name)).collect();
    assert!(
        unrecorded.is_empty(),
        "these measure a length and the census does not record them: {unrecorded:?}"
    );
    assert!(
        phantom.is_empty(),
        "the census records these, and they measure nothing: {phantom:?}"
    );
}

/// The record says *which* domain, and a row that said the other one is a record that has drifted.
#[test]
fn the_recorded_domain_is_the_code_s_domain() {
    for (name, domain) in recorded() {
        let code = if let Some((_, domain)) = NOT_ROWS.iter().find(|(row, _)| *row == name) {
            *domain
        } else {
            extent(&name)
        };
        assert_eq!(code.name(), domain, "`{name}` is recorded as `{domain}`");
    }
}

/// One row per property: a name written twice would let the first silently win.
#[test]
fn the_census_names_each_property_once() {
    let mut names: Vec<String> = recorded().into_iter().map(|(name, _)| name).collect();
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count, "a property is recorded twice");
}

/// Each of the three domains is reachable, and the fourth is what every other row *is*.
#[test]
fn every_domain_has_a_row() {
    let census = expected();
    for domain in [Extent::Allocation, Extent::Distance, Extent::Paint] {
        assert!(
            census.iter().any(|(_, row)| *row == domain),
            "no property is a `{}`",
            domain.name()
        );
    }
    assert!(!Extent::NotAMeasurement.measures());
    for word in ["fill", "justify", "tab-index", "z", "aspect-ratio"] {
        assert_eq!(extent(word), Extent::NotAMeasurement, "`{word}`");
    }
}

/// The two names that are not rows still answer, because a size is an allocation.
#[test]
fn a_size_is_an_allocation_without_a_row() {
    assert_eq!(extent("w"), Extent::Allocation);
    assert_eq!(extent("h"), Extent::Allocation);
    assert!(!GROUP_PROPERTIES.iter().any(|property| property.name == "w"));
    // A kebab spelling reaches the same row as its Rust name.
    assert_eq!(extent("auto-rows"), Extent::Allocation);
    // A refinement is a row of its own and answers from it, which is what lets a written length
    // reach `min-w` at all; it is a share of the space, so it is an allocation like a size.
    assert_eq!(extent("min-w"), Extent::Allocation);
    assert!(GROUP_PROPERTIES.iter().any(|property| property.name == "min_w"));
}
