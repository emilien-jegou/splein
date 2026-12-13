// Responsibility: Generates and gates `components-inventory.json` — every component this workspace ships, with the props its `MANIFEST` declares.
//
//! `dsl-inventory.json` answers "what can an author write on a tag"; this file answers the other
//! half: "which components exist, and what does each one take". The two halves are different
//! mechanisms and that is why they are two documents. A tag's props are a *table* the `view!` macro
//! lowers through, so `riode-macro-support` can render them without running anything. A component's
//! props are a `const MANIFEST` the `#[component]` macro writes into its props type, so the only way
//! to read them is to ask the type — which is what this test does, one entry per component.
//!
//! Three gates, because three things can go wrong:
//!
//! - **the document drifts from the code** — the committed file is compared with a fresh render, so
//!   a prop that changes shape fails here rather than in a reader's hands;
//! - **a component lands and nobody lists it** — the source is scanned for `#[component]` at column
//!   zero, which is where a real declaration sits (a test-only component is inside a `mod`, so it is
//!   indented, and a test file is not in `src/`). The set of names must equal the document's;
//! - **the page that documents them drifts** — `80ComponentReference.mdx` must name every component
//!   and every argument, so nobody has to read the JSON to use one.
//!
//! Regenerate with:
//!
//! ```text
//! RIODE_UPDATE_COMPONENTS=1 cargo test -p riode --test components_inventory
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use riode::dsl::component_manifest::ComponentArg;

/// One component the workspace ships: the tag an author writes, the crate that declares it, and the
/// props type whose `MANIFEST` is its argument list.
struct Shipped {
    tag: &'static str,
    krate: &'static str,
    manifest: &'static [ComponentArg],
}

/// Every component a call site can name, in the order a page should teach them.
///
/// This list is the one hand-maintained thing here, and the source scan below is what keeps it
/// honest: a `#[component]` that is not in this list fails the suite by name.
fn shipped() -> Vec<Shipped> {
    let mut out = vec![
        Shipped {
            tag: "Provider",
            krate: "riode-core",
            manifest: riode::dsl::ProviderProps::MANIFEST,
        },
        Shipped {
            tag: "FocusScope",
            krate: "riode-primitives",
            manifest: riode::prelude::FocusScopeProps::MANIFEST,
        },
        Shipped {
            tag: "Focusable",
            krate: "riode-primitives",
            manifest: riode::prelude::FocusableProps::MANIFEST,
        },
        Shipped {
            tag: "Input",
            krate: "riode-primitives",
            manifest: riode_primitives::field::input::InputProps::MANIFEST,
        },
        Shipped {
            tag: "TextArea",
            krate: "riode-primitives",
            manifest: riode_primitives::field::text_area::TextAreaProps::MANIFEST,
        },
    ];
    out.sort_by_key(|entry| entry.tag);
    out
}

/// The repository root, from this crate's own location.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root is reachable from the test crate")
}

/// A JSON string literal: the manifest's text is source text, so it can hold anything.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// One `ComponentArg` row, one line, keys in a fixed order.
///
/// The order is stated rather than derived: a document two tools read must be byte-identical for two
/// equal inputs, and a `BTreeMap` would be an allocation per row to say the same thing.
fn argument_row(argument: &ComponentArg) -> String {
    let default = match argument.default {
        Some(text) => quoted(text),
        None => "null".to_string(),
    };
    let grammar = match argument.grammar {
        Some(text) => quoted(text),
        None => "null".to_string(),
    };
    // `MANIFEST` reports what the macro knows: no default, no children, no expand. An `Option<T>`
    // argument is still one a call site may omit, so the document asks the one question an author
    // asks — "must I write this?" — and the type text is the answer. The interpretation lives here,
    // on the consuming side, which is the contract `ComponentArg` states for itself.
    let required = argument.is_required() && !argument.ty.starts_with("Option<");
    format!(
        "        {{ \"name\": {}, \"type\": {}, \"default\": {}, \"required\": {}, \
         \"children\": {}, \"expand\": {}, \"grammar\": {} }}",
        quoted(argument.name),
        quoted(argument.ty),
        default,
        required,
        argument.children,
        argument.expand,
        grammar
    )
}

/// The whole inventory, as one deterministic JSON document.
fn json() -> String {
    let mut out = String::from("{\n  \"version\": 1,\n  \"components\": [\n");
    let rows: Vec<String> = shipped()
        .iter()
        .map(|entry| {
            let arguments: Vec<String> = entry.manifest.iter().map(argument_row).collect();
            format!(
                "    {{\n      \"tag\": {},\n      \"crate\": {},\n      \"arguments\": [\n{}\n      ]\n    }}",
                quoted(entry.tag),
                quoted(entry.krate),
                arguments.join(",\n")
            )
        })
        .collect();
    out.push_str(&rows.join(",\n"));
    out.push_str("\n  ]\n}\n");
    out
}

/// The committed document is the rendered one.
#[test]
fn the_committed_inventory_matches_the_manifests() {
    let path = repo_root().join("components-inventory.json");
    let rendered = json();
    if std::env::var_os("RIODE_UPDATE_COMPONENTS").is_some() {
        fs::write(&path, &rendered).expect("the inventory is writable");
        return;
    }
    let committed = fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error} — regenerate with \
             RIODE_UPDATE_COMPONENTS=1 cargo test -p riode --test components_inventory",
            path.display()
        )
    });
    assert_eq!(
        committed, rendered,
        "components-inventory.json is behind the manifests; regenerate it"
    );
}

/// Every `#[component]` in shipped source is in the list above, and the list names nothing else.
#[test]
fn the_source_declares_exactly_the_components_listed() {
    let found = declared_in_source(&repo_root());
    let listed: BTreeSet<&str> = shipped().iter().map(|entry| entry.tag).collect();
    let missing: Vec<&&str> = found.difference(&listed).collect();
    let stale: Vec<&&str> = listed.difference(&found).collect();
    assert!(
        missing.is_empty(),
        "these components are declared in source and not in `components-inventory.json`: {missing:?}"
    );
    assert!(
        stale.is_empty(),
        "these are listed and no longer declared in shipped source: {stale:?}"
    );
}

/// The names of every `#[component]` a shipped file declares as public.
///
/// Three rules make this scan exact, and each fails in the loud direction, by naming something that
/// has no props type to list:
///
/// - **column zero** — a real declaration is at the top of its file, while a component inside a `mod`
///   (a test probe, a private wrapper) is indented;
/// - **`pub fn`** — `Viewport` in `scroll/view.rs` is a `#[component]` and deliberately not one an
///   author can name ("it is not a call site's tag, it declares no props an author writes"), so the
///   visibility is the question, not the attribute;
/// - **not a test path** — a test file is not under `src/` and a probe is not shipped.
fn declared_in_source(root: &Path) -> BTreeSet<&'static str> {
    let mut found: BTreeSet<&'static str> = BTreeSet::new();
    let mut files: Vec<PathBuf> = Vec::new();
    collect_sources(&root.join("crates"), &mut files);
    for file in files {
        let text = fs::read_to_string(&file).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !line.starts_with("#[component]") {
                continue;
            }
            if let Some(name) = declaration_after(&lines[index + 1..]) {
                // Leaked on purpose: a test process is short, and the set is five entries.
                found.insert(Box::leak(name.into_boxed_str()));
            }
        }
    }
    found
}

/// The `fn` name a component's attribute is attached to, skipping whatever else is written between.
fn declaration_after(lines: &[&str]) -> Option<String> {
    for line in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with("#[") {
            continue;
        }
        let rest = line.strip_prefix("pub fn ")?;
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        return (!name.is_empty()).then_some(name);
    }
    None
}

/// Every `.rs` under a `src/` directory, skipping the test and macro-crate paths.
fn collect_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if name == "target" || name == "node_modules" {
                continue;
            }
            collect_sources(&path, out);
            continue;
        }
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name.ends_with("_probe.rs") {
            continue;
        }
        // Shipped source only: a declaration in a test is not a component an author can name, and a
        // macro crate's `#[component]` is a doc example rather than a component.
        let text_path = path.to_string_lossy().to_string();
        if text_path.contains("/tests/") || text_path.contains("/macros/src/") {
            continue;
        }
        out.push(path);
    }
}

/// The reference page names every component and every argument it takes.
#[test]
fn the_component_reference_page_lists_them_all() {
    let path = repo_root().join("documentation/src/components/sections/80ComponentReference.mdx");
    let page = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let mut problems: Vec<String> = Vec::new();
    for entry in shipped() {
        if !page.contains(entry.tag) {
            problems.push(format!("component `{}` is not named", entry.tag));
        }
        for argument in entry.manifest {
            if !page.contains(argument.name) {
                problems.push(format!(
                    "`{}` argument `{}` is not named",
                    entry.tag, argument.name
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "the component reference is behind the manifests:\n  {}",
        problems.join("\n  ")
    );
}
