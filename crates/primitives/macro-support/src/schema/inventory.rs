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
//! RIODE_UPDATE_INVENTORY=1 cargo test -p riode-macro-support --lib inventory
//! ```
//!
//! What is *not* here: a component's props. Those are its own `MANIFEST`
//! (`dsl::component_manifest::ComponentArg`), produced by `#[component]` in the crate that declares
//! it, so a document of every component in a workspace is a runtime walk rather than a table.

use super::namespace::NAMESPACES;
use super::props::{GroupProperty, AXIS, BUILTIN, FLOW, GATED, LITERAL, PAIR, VIEWPORT, GROUP_PROPERTIES};
use super::sizes::Size;
use super::tags::{Tag, TAGS};

/// The document's own version, so a reader can refuse a shape it does not know.
///
/// Bumped only when the JSON's *shape* changes — a new tag or a renamed property is content, and a
/// consumer that reads `tags[].name` keeps working across every one of those.
pub const VERSION: u32 = 1;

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
            let members: Vec<String> = match namespace.declared_members() {
                Some(members) => members.iter().copied().map(spelling).collect(),
                // `text:` states its members as property rows, so the table says them once: a
                // second list beside it would be the drift this document exists to catch. The rows
                // are snake, because a row is a Rust name; an attribute is kebab, so the document
                // says what an author types.
                None => super::props::names_with_prefix(namespace.name)
                    .iter()
                    .map(|member| spelling(member))
                    .collect(),
            };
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
    let flags = tag.flags;
    let mut kinds: Vec<&str> = Vec::new();
    for (flag, name) in [
        (super::tags::GROUP, "group"),
        (super::tags::LEAF, "leaf"),
        (super::tags::TEXT, "text"),
        (super::tags::RAW_TEXT, "raw-text"),
        (super::tags::BAKES_MARKUP, "bakes-markup"),
        (super::tags::RUNTIME, "runtime"),
        (super::tags::COMPONENT, "component"),
        (super::tags::IMAGE, "image"),
        (super::tags::AXIS_PRESET, "axis-preset"),
        (super::tags::VIEWPORT, "viewport"),
    ] {
        if flags & flag != 0 {
            kinds.push(name);
        }
    }
    let axis = match super::tags::main_track_property(tag.name) {
        Some(track) => format!("\"{track}\""),
        None => "null".to_string(),
    };
    format!(
        "    {{ \"name\": \"{}\", \"item\": \"{}\", \"kinds\": [{}], \"main_track\": {axis} }}",
        tag.name,
        tag.item,
        kinds
            .iter()
            .map(|kind| format!("\"{kind}\""))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// One property row: its spelling, the setter it lowers to, and every category it carries.
fn property_row(property: &GroupProperty) -> String {
    let flags = property.flags;
    let mut kinds: Vec<&str> = Vec::new();
    for (flag, name) in [
        (BUILTIN, "builtin"),
        (LITERAL, "literal"),
        (PAIR, "pair"),
        (FLOW, "flow"),
        (AXIS, "axis"),
        (VIEWPORT, "viewport"),
        (GATED, "gated"),
    ] {
        if flags & flag != 0 {
            kinds.push(name);
        }
    }
    format!(
        "    {{ \"name\": \"{}\", \"setter\": \"{}\", \"takes_value\": {}, \"kinds\": [{}] }}",
        property.name,
        property.setter.unwrap_or(property.name),
        property.takes_value,
        kinds
            .iter()
            .map(|kind| format!("\"{kind}\""))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// One member name as a quoted JSON string in the spelling a call site writes: kebab.
fn spelling(member: &str) -> String {
    format!("\"{}\"", member.replace('_', "-"))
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
