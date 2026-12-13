// Responsibility: The vocabulary artifact an app writes for its editor — the JSON one call renders.

//! `components-inventory.json` answers "which components exist, and what does each take". An *app's*
//! components are not in it, and cannot be: their rows are written by the `#[component]` macro into
//! the app's own props types, so the only process that can read them is the one that links them.
//!
//! That process is the app's own build. So the artifact is a file the app writes and the language
//! server reads — `riode-lsp` already accepts it through `initializationOptions.vocabulary`, and
//! defaults to `<root>/target/riode/vocabulary.json`, which is what [`default_path`] answers.
//!
//! ```ignore
//! // in a test or a small bin of the app's own crate
//! use riode::dsl::component_manifest::ComponentArg;
//! use riode::dsl::vocabulary_artifact::{write, Entry};
//!
//! write(
//!     &Entry { tag: "Spark", krate: "my-app", manifest: SparkProps::MANIFEST },
//! )
//! .expect("the artifact is writable");
//! ```
//!
//! **The format is written here and nowhere else.** It used to be rendered inside this repository's
//! own inventory test, which meant an app copying it copied a rendering rather than calling one; one
//! document with two authors is a document that drifts.
//!
//! Two rules the shape follows from the reader:
//!
//! - **Byte-identical for equal input.** Key order is stated, not derived from a map, because two
//!   tools reading one file must not disagree about it and a rebuild that changes nothing should
//!   change nothing.
//! - **Silent when absent.** The server treats a missing or malformed file as "the app declares
//!   nothing", so writing it is an opt-in an app can take later without breaking its editor.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::component_manifest::ComponentArg;

/// One component row: the tag an author writes, the crate that declares it, and its arguments.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    /// The tag as a `view!` writes it — `Spark`, capitalised the way a component is.
    pub tag: &'a str,
    /// The crate that declares it, for a reader that wants to name the source.
    pub krate: &'a str,
    /// The props type's `MANIFEST`.
    pub manifest: &'a [ComponentArg],
}

/// The artifact as one deterministic JSON document.
#[must_use]
pub fn render(entries: &[Entry<'_>]) -> String {
    let mut out = String::from("{\n  \"version\": 1,\n  \"components\": [\n");
    let rows: Vec<String> = entries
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

/// Writes the artifact to `path`, creating the directory it names.
///
/// One file, replaced whole: an artifact can lose a component as easily as gain one, and a merge
/// would leave a tag the app deleted completing forever.
pub fn write_to(path: &Path, entries: &[Entry<'_>]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, render(entries))
}

/// Writes the artifact where the language server looks for it by default:
/// `<crate>/target/riode/vocabulary.json` — the app's own target dir, honouring `CARGO_TARGET_DIR`.
///
/// The directory is the app crate's (`CARGO_MANIFEST_DIR` is baked at compile time), because the
/// server's default is resolved from the workspace root it was opened on and the two must agree.
pub fn write(entries: &[Entry<'_>]) -> io::Result<PathBuf> {
    let path = default_path().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no target directory: CARGO_MANIFEST_DIR is unset in this build",
        )
    })?;
    write_to(&path, entries)?;
    Ok(path)
}

/// Where the default artifact lives, or `None` in a build that has no target directory.
#[must_use]
pub fn default_path() -> Option<PathBuf> {
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).or_else(|| {
        std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .map(|dir| dir.join("target"))
    })?;
    Some(target.join("riode").join("vocabulary.json"))
}

/// A JSON string literal: a manifest's text is source text, so it can hold anything.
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

/// One argument, one line, keys in a fixed order.
fn argument_row(argument: &ComponentArg) -> String {
    let optional = |text: Option<&str>| match text {
        Some(text) => quoted(text),
        None => "null".to_string(),
    };
    // `MANIFEST` reports what the macro knows: no default, no children, no expand. An `Option<T>`
    // argument is still one a call site may omit, so the document answers the question an author
    // asks — "must I write this?" — and the type text is the other half of the answer.
    let required = argument.is_required() && !argument.ty.starts_with("Option<");
    format!(
        "        {{ \"name\": {}, \"type\": {}, \"default\": {}, \"required\": {}, \
         \"children\": {}, \"expand\": {}, \"grammar\": {} }}",
        quoted(argument.name),
        quoted(argument.ty),
        optional(argument.default),
        required,
        argument.children,
        argument.expand,
        optional(argument.grammar)
    )
}

#[cfg(test)]
#[path = "vocabulary_artifact_tests.rs"]
mod vocabulary_artifact_tests;
