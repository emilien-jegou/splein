// Responsibility: The gate that keeps `dsl-inventory.json` equal to the tables it is generated from.

//! A generated document that nothing regenerates is a document that describes last month's vocabulary.
//! The file is committed — a site page, a panel or a reviewer reads it without a build — so the check
//! here is the only thing standing between it and silent rot: render the tables, compare the bytes.
//!
//! Regenerate after an intended change:
//!
//! ```text
//! RIODE_UPDATE_INVENTORY=1 cargo test -p riode-vocabulary --lib inventory
//! ```

use std::path::PathBuf;

/// The committed document, at the repository root beside `missing-features.md`.
fn document_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("dsl-inventory.json")
}

#[test]
fn the_committed_inventory_is_what_the_tables_say() {
    let rendered = super::json();
    let path = document_path();
    if std::env::var_os("RIODE_UPDATE_INVENTORY").is_some() {
        std::fs::write(&path, &rendered)
            .unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error} — regenerate it with RIODE_UPDATE_INVENTORY=1 \
             cargo test -p riode-vocabulary --lib inventory",
            path.display()
        )
    });
    assert!(
        committed == rendered,
        "{} is stale: the tables changed and the document did not. Regenerate it with \
         RIODE_UPDATE_INVENTORY=1 cargo test -p riode-vocabulary --lib inventory",
        path.display()
    );
}

#[test]
fn the_document_states_every_tag_and_property_the_macro_knows() {
    // The gate above would pass on a document that listed nothing, so this asserts the content it is
    // supposed to carry rather than trusting the comparison alone.
    let json = super::json();
    for tag in super::TAGS {
        assert!(
            json.contains(&format!("\"name\": \"{}\", \"item\": \"{}\"", tag.name, tag.item)),
            "tag `{}` is missing from the document",
            tag.name
        );
    }
    for property in super::GROUP_PROPERTIES {
        assert!(
            json.contains(&format!("\"name\": \"{}\", \"setter\"", property.name)),
            "property `{}` is missing from the document",
            property.name
        );
    }
    for size in super::Size::ALL {
        assert!(
            json.contains(&format!("{{ \"name\": \"{}\" }}", size.name())),
            "size `{}` is missing from the document",
            size.name()
        );
    }
}

#[test]
fn a_container_property_states_its_categories_rather_than_a_bare_name() {
    // `gap` is the flow vocabulary's, and the document has to say so: a consumer that only saw a name
    // could not tell `gap` on a `<g>` (refused) from `gap` on a `<col>` (the tag's own fact).
    let json = super::json();
    assert!(
        json.contains(
            "{ \"name\": \"gap\", \"setter\": \"gap\", \"takes_value\": true, \"extent\": \"distance\", \
             \"kinds\": ["
        ),
        "`gap` lost its row shape"
    );
    assert!(json.contains("\"flow\""), "the document states no flow properties");
    // The extent is its own field rather than a category word: a consumer that read `kinds` would
    // otherwise have to know that one of them is about the value and the rest about the property.
    assert!(
        json.contains("\"name\": \"fill\", \"setter\": \"fill\", \"takes_value\": true, \"extent\": \"none\""),
        "a property that measures nothing states `none`"
    );
    assert!(
        !json.contains("\"kinds\": [\"distance\"") && !json.contains(",\"distance\""),
        "the extent is not a kind"
    );
}

#[test]
fn a_text_namespace_member_is_derived_from_the_table_not_declared_beside_it() {
    // `text:` has no member list of its own; the document reads the rows, which is the only reason the
    // two can never disagree.
    let json = super::json();
    assert!(
        json.contains("\"name\": \"text\", \"members\": ["),
        "the `text` namespace is missing from the document"
    );
    let text = json
        .split("\"name\": \"text\", \"members\": [")
        .nth(1)
        .expect("the namespace is written");
    assert!(
        text.starts_with("\"align\""),
        "the `text` members are the table's own rows in table order, starting at `align`: {}",
        &text[..text.len().min(40)]
    );
    // A member is an attribute, so it is kebab even though the row it comes from is a Rust name.
    assert!(
        text.contains("\"max-lines\""),
        "the `text` members lost their attribute spelling: {}",
        &text[..text.len().min(120)]
    );
}
