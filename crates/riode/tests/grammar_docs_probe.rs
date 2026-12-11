// Responsibility: Asserts every published grammar's doc states the six things a change to a grammar
// starts with — vocabulary, value, parser, errors, run-time twin, Rust equivalent.

//! The gate `roadmap/grammars.md` asks for: no grammar item is undocumented.
//!
//! `cargo doc` cannot be asked "does this item's doc mention the parser path", so this reads the
//! façade's source. That is the same technique the project's own lint uses for responsibility
//! headers, and it fails for the same reason a lint does: a doc block that loses a section is
//! invisible in review and expensive to notice later, when the question is "which of these five
//! functions is the real parser".

use std::fs;
use std::path::Path;

/// The six sections every grammar item owes, in the order they read.
const SECTIONS: [&str; 6] = [
    "Vocabulary:",
    "Value:",
    "Parser:",
    "Errors:",
    "Run-time twin:",
    "Rust equivalent:",
];

/// The published grammars, by the name a call site writes, and the line that publishes each.
///
/// The needle is what the doc block sits above; `filter` is the one published as a proc macro rather
/// than as a `syntax` wrapper's `__prop`, because its prop has no string setter to wrap.
const PUBLISHED: [(&str, &str); 9] = [
    ("fill", "__prop as paint;"),
    ("shadow", "__prop as shadow;"),
    ("filter", "pub use ::riode_primitives_macros::filter;"),
    ("stroke", "__prop as stroke;"),
    ("outline", "__prop as outline;"),
    ("shape", "__prop as shape;"),
    ("mask", "__prop as mask;"),
    ("transform", "__prop as transform;"),
    ("sizing", "__prop as sizing;"),
];

fn facade_source() -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    let path = Path::new(root).join("src/lib.rs");
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// The `pub mod grammar { … }` block, so a needle that also appears at the crate root (`filter`) is
/// read where the six sections live.
fn grammar_module(source: &str) -> &str {
    let start = source
        .find("pub mod grammar {")
        .expect("the grammar module is in the façade");
    let close = source[start..]
        .find("\n}\n")
        .expect("the grammar module is closed");
    &source[start..start + close]
}

/// The `///` block immediately above `needle`, as one string.
fn doc_above(source: &str, needle: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.trim_end().ends_with(needle))
        .unwrap_or_else(|| panic!("`{needle}` is not published in the façade"));
    let mut block = Vec::new();
    for line in lines[..at].iter().rev() {
        let text = line.trim();
        if !text.starts_with("///") {
            break;
        }
        block.push(text.trim_start_matches("///").trim());
    }
    block.reverse();
    block.join("\n")
}

#[test]
fn every_published_grammar_documents_its_six_sections() {
    let source = facade_source();
    let module = grammar_module(&source);
    for (grammar, needle) in PUBLISHED {
        let block = doc_above(module, needle);
        for section in SECTIONS {
            assert!(
                block.contains(section),
                "`grammar::{grammar}` does not document `{section}`:\n{block}"
            );
        }
    }
}

/// The call-site macros carry a doc too, even when it is one line pointing at the full entry.
#[test]
fn every_call_site_macro_is_documented() {
    let source = facade_source();
    for needle in [
        "pub use grammar::paint as fill;",
        "pub use grammar::shadow;",
        "pub use grammar::stroke;",
        "pub use grammar::outline;",
        "pub use grammar::shape;",
        "pub use grammar::mask;",
        "pub use grammar::sizing;",
        "pub use grammar::transform;",
        "pub use ::riode_primitives_macros::filter;",
    ] {
        let block = doc_above(&source, needle);
        assert!(!block.is_empty(), "`{needle}` has no doc comment");
    }
}

/// The parser path each doc names has to be a real module, or the doc is a promise the tree does not
/// keep. Cheap check: the module exists in the source of the crate the doc names.
///
/// Two crates own grammars now (`roadmap/crate.md`, C3): the kit in `riode-grammar`, and the paint
/// families in `riode-primitives/grammar`. The doc says which, so this reads both.
#[test]
fn every_named_parser_exists() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roots = [
        ("riode_grammar", manifest.join("../core/riode-grammar/src")),
        (
            "riode_primitives_grammar",
            manifest.join("../core/riode-primitives/grammar/src"),
        ),
    ];
    let source = facade_source();
    let module = grammar_module(&source);
    for (grammar, needle) in PUBLISHED {
        let block = doc_above(module, needle);
        let parser = block
            .lines()
            .find_map(|line| {
                let line = line.trim().strip_prefix("- Parser: `")?;
                let (krate, rest) = line.split_once("::")?;
                Some((krate, rest))
            })
            .unwrap_or_else(|| panic!("`grammar::{grammar}` names no parser path"));
        let (krate, rest) = parser;
        let (root_name, root) = roots
            .iter()
            .find(|(name, _)| *name == krate)
            .unwrap_or_else(|| {
                panic!("`grammar::{grammar}` names `{krate}`, which owns no grammar crate")
            });
        let module = rest.split(['`', ':', ',']).next().unwrap_or_default().trim();
        let path = root.join(format!("{module}.rs"));
        assert!(
            path.is_file(),
            "`grammar::{grammar}` names `{root_name}::{module}`, which is not a module there ({})",
            path.display()
        );
    }
}
