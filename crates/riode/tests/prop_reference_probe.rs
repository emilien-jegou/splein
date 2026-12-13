// Responsibility: Asserts the hand-written attribute reference and the site name every tag and property
// the macro knows, checked against the generated `dsl-inventory.json`.
//
//! The prop reference is prose. That is the right shape for it — a table cannot explain that
//! `left=10 right=90` is a box 80 wide — but prose drifts: a property lands in the table and the page
//! never hears about it, and nothing fails. `missing-features.md` lists exactly that as the reason the
//! DSL has no inventory.
//!
//! The inventory is the join: `riode-macro-support` renders it from the tables the macro itself lowers
//! through (`schema::inventory`), a test beside it keeps the committed file equal to the tables, and
//! this probe reads the file. So the chain is code → document → page, and every link has a gate.
//!
//! Two questions, because the two halves differ:
//!
//! - **every property** is in `40PropReference.mdx`, which is the page that claims to be the whole
//!   vocabulary;
//! - **every tag** is somewhere on the site, because a leaf's home is its own page (`<vec>` lives on
//!   the vector page, not in the reference table) and the check that matters is "nobody can read
//!   about this tag anywhere", not "this one page repeats the tag list".

use std::fs;
use std::path::{Path, PathBuf};

/// The repository root, from this crate's own location.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root is reachable from the test crate")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Every property name the inventory lists.
///
/// A scanner rather than a JSON parser: this crate has no serde dependency and a test that needed one
/// would be adding a parser to check a document whose only consumer is a pair of eyes. The shape is
/// fixed by the emitter (`"name": "x", "setter"`), and the emitter's own test pins it.
fn property_names(json: &str) -> Vec<&str> {
    json.lines()
        .filter(|line| line.contains("\"setter\""))
        .filter_map(|line| {
            let start = line.find("\"name\": \"")? + "\"name\": \"".len();
            let rest = &line[start..];
            let end = rest.find('"')?;
            Some(&rest[..end])
        })
        .collect()
}

/// Every tag name the inventory lists.
fn tag_names(json: &str) -> Vec<&str> {
    json.lines()
        .filter(|line| line.contains("\"item\""))
        .filter_map(|line| {
            let start = line.find("\"name\": \"")? + "\"name\": \"".len();
            let rest = &line[start..];
            let end = rest.find('"')?;
            Some(&rest[..end])
        })
        .collect()
}

/// Whether a page names this property, in any of the spellings a page may use for it.
///
/// A row's name is a Rust name (`text_fs`); an attribute is kebab; a container writes the namespaced
/// form (`text:fs`) while `<text>` writes the bare one (`fs`). All three are the same property, and a
/// page that says one of them has documented it.
fn names_property(page: &str, property: &str) -> bool {
    let kebab = property.replace('_', "-");
    if page.contains(&kebab) {
        return true;
    }
    match property.strip_prefix("text_") {
        Some(member) => page.contains(&member.replace('_', "-")),
        None => false,
    }
}

#[test]
fn the_attribute_reference_names_every_property_the_macro_accepts() {
    let root = repo_root();
    let json = read(&root.join("dsl-inventory.json"));
    let page = read(&root.join("documentation/src/components/sections/40PropReference.mdx"));
    let missing: Vec<&str> = property_names(&json)
        .into_iter()
        .filter(|property| !names_property(&page, property))
        .collect();
    assert!(
        missing.is_empty(),
        "the attribute reference does not name {missing:?} — every property in `dsl-inventory.json` \
         belongs on that page, or the page is not the whole vocabulary it says it is"
    );
}

#[test]
fn every_tag_the_macro_lowers_is_documented_somewhere_on_the_site() {
    let root = repo_root();
    let json = read(&root.join("dsl-inventory.json"));
    let mut site = String::new();
    let sections = root.join("documentation/src/components/sections");
    let mut pages: Vec<PathBuf> = fs::read_dir(&sections)
        .expect("the sections folder is there")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "mdx"))
        .collect();
    pages.sort();
    for page in pages {
        site.push_str(&read(&page));
    }
    let missing: Vec<&str> = tag_names(&json)
        .into_iter()
        .filter(|tag| !site.contains(&format!("<{tag}")) && !site.contains(&format!("`{tag}`")))
        .collect();
    assert!(
        missing.is_empty(),
        "no page mentions the tag(s) {missing:?} — a tag with no page is a tag only the compiler knows"
    );
}

#[test]
fn the_scanners_read_the_shape_they_claim_to() {
    // The two probes above are only as good as this: a document that stopped writing `"setter"` would
    // make the first test pass by finding nothing at all. So the counts are pinned, and a vocabulary
    // that grows says so here — which is the reminder to document the new name.
    let root = repo_root();
    let json = read(&root.join("dsl-inventory.json"));
    let namespaces = json.lines().filter(|line| line.contains("\"members\"")).count();
    assert_eq!(
        (tag_names(&json).len(), property_names(&json).len(), namespaces),
        (13, 138, 2),
        "the vocabulary's size changed: document the new name (the probes above already demand it) \
         and update these counts"
    );
}

#[test]
fn a_property_no_page_names_would_fail_the_gate() {
    // The gate's own falsification, so nobody has to trust it: a property the emitter does not produce
    // is what a stale page looks like from this side.
    let page = "| `gap` | spacing |";
    assert!(names_property(page, "gap"));
    assert!(!names_property(page, "self_justify"));
    assert!(
        names_property("| `self-justify` | one child |", "self_justify"),
        "a kebab spelling is the property"
    );
    assert!(
        names_property("| `text:fs` | size |", "text_fs"),
        "a namespaced spelling is the property"
    );
}
