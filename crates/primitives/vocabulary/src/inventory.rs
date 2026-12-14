// Responsibility: The whole vocabulary as JSON — tags, properties, namespaces — generated from the tables.
//
//! The tables in this folder are the DSL's only declaration: the `view!` macro lowers through them, so
//! a tag it does not know is a tag that does not exist. Nothing outside the compiler could read them,
//! which is why the attribute reference is hand-written prose that no gate can check against the code.
//!
//! This module is the missing door: [`json`] renders every table as one deterministic document, and
//! `dsl-inventory.json` at the repository root is that document, committed. `inventory_tests.rs`
//! regenerates it and fails when the two disagree, so the file cannot quietly become a description of
//! last month's vocabulary.
//!
//! Regenerate with:
//!
//! ```text
//! RIODE_UPDATE_INVENTORY=1 cargo test -p riode-vocabulary --lib inventory
//! ```
//!
//! What is *not* here: a component's props. Those are its own `MANIFEST`
//! (`dsl::component_manifest::ComponentArg`), produced by `#[component]` in the crate that declares
//! it, so a document of every component in a workspace is a runtime walk rather than a table.

use super::namespace::NAMESPACES;
use super::props::{GroupProperty, GROUP_PROPERTIES};
use super::sizes::Size;
use super::tags::{Tag, TAGS};

/// The document's own version, so a reader can refuse a shape it does not know.
///
/// Bumped only when the JSON's *shape* changes — a new tag or a renamed property is content, and a
/// consumer that reads `tags[].name` keeps working across every one of those.
///
/// `2`: a property row gained `extent`, which is a field a consumer reading the old shape would not
/// know to expect beside `kinds`.
pub const VERSION: u32 = 2;

/// The whole vocabulary, as one deterministic JSON document.
///
/// Deterministic in the strong sense: same code, same bytes. Every list is table order, every object
/// writes its keys in one fixed order, and there is no map whose iteration order could leak in — which
/// is what makes "the file changed" mean "the vocabulary changed" rather than "the hasher changed".
#[must_use]
pub fn json() -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!("  \"version\": {VERSION},\n"));
    out.push_str("  \"tags\": [\n");
    out.push_str(&list(TAGS.iter().map(tag_row).collect()));
    out.push_str("  ],\n");
    out.push_str("  \"properties\": [\n");
    out.push_str(&list(GROUP_PROPERTIES.iter().map(property_row).collect()));
    out.push_str("  ],\n");
    out.push_str("  \"sizes\": [\n");
    out.push_str(&list(
        Size::ALL.iter().map(|size| format!("{{ \"name\": \"{}\" }}", size.name())).collect(),
    ));
    out.push_str("  ],\n");
    out.push_str("  \"namespaces\": [\n");
    let namespaces: Vec<String> = NAMESPACES
        .iter()
        .map(|namespace| {
            let members: Vec<String> = namespace
                .members()
                .iter()
                .map(|member| format!("\"{member}\""))
                .collect();
            format!(
                "    {{ \"name\": \"{}\", \"members\": [{}] }}",
                namespace.name,
                members.join(", ")
            )
        })
        .collect();
    out.push_str(&namespaces.join(",\n"));
    out.push_str("\n  ]\n}\n");
    out
}

/// One tag row: what the tag is, what it lowers to, and the track property its axis owns.
fn tag_row(tag: &Tag) -> String {
    let axis = match super::tags::main_track_property(tag.name) {
        Some(track) => format!("\"{track}\""),
        None => "null".to_string(),
    };
    format!(
        "    {{ \"name\": \"{}\", \"item\": \"{}\", \"kinds\": [{}], \"main_track\": {axis} }}",
        tag.name,
        tag.item,
        quoted(super::tags::kinds(tag))
    )
}

/// One property row: its spelling, the setter it lowers to, every category it carries, and what its
/// number measures.
///
/// The extent is not a category — the `kinds` list is about who implements the property and how it is
/// written, and this is about what its value is — so it is a field of its own rather than an eighth
/// word in that list.
fn property_row(property: &GroupProperty) -> String {
    format!(
        "    {{ \"name\": \"{}\", \"setter\": \"{}\", \"takes_value\": {}, \"extent\": \"{}\", \
         \"kinds\": [{}] }}",
        property.name,
        super::props::setter(property),
        super::props::takes_value(property),
        property.extent.name(),
        quoted(super::props::kinds(property))
    )
}

/// Names as a JSON array body: one quoted word each, in the order they were given.
fn quoted<'a>(words: impl Iterator<Item = &'a str>) -> String {
    words
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Rows as a JSON array body, indented, one per line.
fn list(rows: Vec<String>) -> String {
    if rows.is_empty() {
        return String::new();
    }
    format!("{}\n", rows.join(",\n"))
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod inventory_tests;
