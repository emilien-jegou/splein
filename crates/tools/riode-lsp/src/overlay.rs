// Responsibility: Reading a workspace's own vocabulary artifact — the components an editor cannot link.

//! The one half of the vocabulary that arrives as data.
//!
//! A tag row for the DSL's own elements is a table the macro lowers through, so the server links it.
//! A component's arguments are a `const MANIFEST` on the app's props record, written by
//! `#[component]` in whichever crate declares it — and a language server never runs the app. The
//! artifact is how that gap is crossed: the app's build writes it, the server reads it, and the shape
//! is the one `crates/riode/tests/components_inventory.rs` already renders, so there is one format
//! rather than two.
//!
//! Three rules keep a missing or stale artifact from being worse than no artifact:
//!
//! - **Absent is empty.** A file that is not there declares nothing; the server does not warn, because
//!   a workspace that has not opted in is the normal case rather than a fault.
//! - **Unreadable is empty.** Malformed JSON is skipped rather than fatal for the same reason: an
//!   editor that refuses to start is worse than one that completes the DSL only.
//! - **Nothing is invented.** An argument row without a name, or a component without a tag, is dropped.
//!   The server may not guess what an app meant.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// One component a workspace declared, with the arguments its props record takes.
pub(crate) struct Declared {
    /// The tag as written.
    pub(crate) tag: String,
    /// The arguments, in declaration order.
    pub(crate) arguments: Vec<Argument>,
}

/// One argument of a declared component.
pub(crate) struct Argument {
    /// The attribute's name.
    pub(crate) name: String,
    /// Its Rust type, as the manifest states it.
    pub(crate) ty: String,
    /// The default the manifest states, when it states one.
    pub(crate) default: Option<String>,
    /// Whether the argument is required.
    pub(crate) required: bool,
    /// The grammar its literal lowers through, when it has one.
    pub(crate) grammar: Option<String>,
    /// Whether this is the children slot, which is not an attribute.
    pub(crate) children: bool,
}

impl Argument {
    /// The hover card for one argument.
    pub(crate) fn card(&self) -> String {
        let mut doc = format!("`{}: {}`", self.name, self.ty);
        if self.required {
            doc.push_str(" — required");
        }
        if let Some(default) = &self.default {
            doc.push_str(&format!(" — defaults to `{default}`"));
        }
        if let Some(grammar) = &self.grammar {
            doc.push_str(&format!(" — written as `{grammar}`"));
        }
        doc
    }
}

/// Where a workspace's artifact lives when it does not say otherwise.
///
/// `target/riode/` rather than the workspace root: the file is a build artifact, and a `target/` an
/// app already gitignores is the one place a generated document belongs.
pub(crate) fn default_path(root: &Path) -> PathBuf {
    root.join("target").join("riode").join("vocabulary.json")
}

/// Every component declared in the artifacts at `paths`, in path order.
pub(crate) fn read(paths: &[PathBuf]) -> Vec<Declared> {
    paths.iter().flat_map(|path| read_one(path)).collect()
}

/// One artifact's components, or none when it cannot be read.
fn read_one(path: &Path) -> Vec<Declared> {
    std::fs::read_to_string(path)
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// The components one artifact's text declares, or none when it is not a document this server reads.
pub(crate) fn parse(text: &str) -> Vec<Declared> {
    let Ok(document) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    rows(&document, "components")
        .filter_map(|row| {
            let tag = string(row, "tag");
            if tag.is_empty() {
                return None;
            }
            let arguments = rows(row, "arguments")
                .filter_map(|argument| {
                    let name = string(argument, "name");
                    (!name.is_empty()).then_some(Argument {
                        name,
                        ty: string(argument, "type"),
                        default: argument
                            .get("default")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        required: flag(argument, "required"),
                        grammar: argument
                            .get("grammar")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        children: flag(argument, "children"),
                    })
                })
                .collect();
            Some(Declared { tag, arguments })
        })
        .collect()
}

/// The rows of a top-level array in one document.
fn rows<'a>(document: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    document
        .get(key)
        .and_then(Value::as_array)
        .map(|rows| rows.iter().collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
}

/// One string field of a row, or an empty string when the row has none.
fn string(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// One boolean field of a row, false when the row has none.
fn flag(row: &Value, key: &str) -> bool {
    row.get(key).and_then(Value::as_bool).unwrap_or(false)
}

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod overlay_tests;
