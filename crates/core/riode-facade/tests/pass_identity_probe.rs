// Responsibility: Asserts that a paint pass which holds mutable interior state declares the revision
// that re-keys a retained chunk, so a stale uniform cannot survive a structural cache hit.

//! The gate `roadmap/render-contract.md` asks for under A07.
//!
//! `Pass::revision()` is the door a stateful pass opens to re-key the chunk cache. The default is
//! the right answer for a pass whose uniforms are a pure function of the geo it reads, and it is the
//! wrong answer for a pass holding a `Cell`, a `RefCell` or a signal: those change without changing
//! the pass's address, so a structural key replays the old uniforms over a changed value — stale
//! colour under a correct-looking hash.
//!
//! Written as a detector over the source because the first stateful pass will be added by someone
//! with no reason to read this file: a review cannot see that a struct grew a `Cell`, and the defect
//! it causes shows up as pixels, not as a failing test. Every shipped pass is a plain value type
//! today (`grep -rn "fn revision" crates/core/riode-primitives/src` finds nothing but the default),
//! so what this pins is the shape the next one has to keep.

use std::fs;
use std::path::{Path, PathBuf};

/// Field types that make a struct's own state mutable behind a shared handle.
///
/// Every one of these can be written after the pass is built, which is exactly what the address in
/// `hash_chain` cannot see.
const INTERIOR_STATE: [&str; 8] = [
    "Cell<",
    "RefCell<",
    "Signal<",
    "Mutex<",
    "RwLock<",
    "Atomic",
    "OnceCell<",
    "OnceLock<",
];

/// The trees a shipped pass can live in.
fn source_roots() -> Vec<PathBuf> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    ["crates/core", "crates/engines"]
        .iter()
        .map(|tree| crates.join(tree))
        .collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // Test sources are out of scope, by the convention every rule in this project uses: the
            // fixtures in this very file hold the shape the scan is looking for.
            if path.file_name().is_some_and(|name| name == "tests") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            // `*_tests.rs` lives in `src/` and is the same exclusion one level down: fixtures, not
            // shipped passes.
            let is_fixture = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("_tests.rs"));
            if !is_fixture {
                out.push(path);
            }
        }
    }
}

/// The body of an `impl … Pass for <Name> … { … }` block, with the type it implements for.
///
/// Brace-matched rather than parsed: this asks one question of the text, and a parser would be a
/// dependency that can disagree with the compiler about a file that does not build.
fn pass_impls(source: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(offset) = rest.find("impl Pass for ") {
        rest = &rest[offset + "impl Pass for ".len()..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let Some(open) = rest.find('{') else {
            continue;
        };
        let mut depth = 0usize;
        let mut end = rest.len();
        for (index, c) in rest[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + index;
                        break;
                    }
                }
                _ => {}
            }
        }
        found.push((name, rest[open..end].to_string()));
        rest = &rest[end..];
    }
    found
}

/// The declaration body of `struct <name>` or `enum <name>`, braces and all.
fn type_body(source: &str, name: &str) -> Option<String> {
    for keyword in ["struct ", "enum "] {
        let needle = format!("{keyword}{name}");
        let mut rest = source;
        while let Some(offset) = rest.find(&needle) {
            rest = &rest[offset + needle.len()..];
            // The name has to end here: `struct Foo` must not match `struct Foobar`.
            if rest.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let Some(open) = rest.find('{') else {
                continue;
            };
            // A tuple struct's fields are before the brace, and a unit struct has none.
            let mut depth = 0usize;
            for (index, c) in rest[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(rest[open..open + index].to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

/// Every shipped pass whose struct holds interior state but which does not declare a revision.
fn undeclared_stateful_passes() -> Vec<String> {
    let mut files = Vec::new();
    for root in source_roots() {
        rust_files(&root, &mut files);
    }
    let mut offenders = Vec::new();
    for path in files {
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        if !source.contains("impl Pass for ") {
            continue;
        }
        for (name, body) in pass_impls(&source) {
            if body.contains("fn revision") {
                continue;
            }
            let Some(fields) = type_body(&source, &name) else {
                continue;
            };
            let holds = INTERIOR_STATE
                .iter()
                .find(|marker| fields.contains(*marker));
            if let Some(marker) = holds {
                offenders.push(format!(
                    "{}: `{name}` holds `{marker}` but does not override `Pass::revision`",
                    path.display()
                ));
            }
        }
    }
    offenders
}

/// A pass that can change under a stable address must say so, or a retained chunk replays it.
#[test]
fn a_stateful_pass_declares_its_revision() {
    let offenders = undeclared_stateful_passes();
    assert!(
        offenders.is_empty(),
        "a pass whose uniforms are not a pure function of the geo it reads has to override \
         `Pass::revision` (see `foundation/pass.rs` and `scene/command/hash.rs`):\n  {}",
        offenders.join("\n  ")
    );
}

/// The detector is only worth its line count if it can fail: a pass holding a `Cell` without a
/// revision is exactly what it is looking for.
///
/// Handed the same text the real scan reads, so the rule this pins is the rule that runs — a probe
/// that asserted a *copy* of the check would keep passing after the check stopped working.
#[test]
fn the_detector_sees_a_stateful_pass_that_says_nothing() {
    let source = r#"
struct Stateful {
    progress: std::rc::Rc<std::cell::Cell<f32>>,
}

impl Pass for Stateful {
    fn body(&self) -> &'static str {
        "fn stateful() -> vec4f { return vec4f(1.0); }"
    }
}
"#;
    let (name, body) = pass_impls(source)
        .into_iter()
        .next()
        .expect("the probe's own impl is found");
    assert_eq!(name, "Stateful");
    assert!(!body.contains("fn revision"), "the probe must not declare one");
    let fields = type_body(source, &name).expect("the probe's own struct is found");
    assert!(
        INTERIOR_STATE.iter().any(|marker| fields.contains(*marker)),
        "the detector's own vocabulary missed a `Cell`"
    );
}

/// A value-only pass is not asked for a number: the default is its honest answer.
#[test]
fn a_value_pass_needs_no_revision() {
    let source = r#"
struct Flat {
    value: f32,
}

impl Pass for Flat {
    fn body(&self) -> &'static str {
        "fn flat() -> vec4f { return vec4f(0.5); }"
    }
}
"#;
    let (name, body) = pass_impls(source).into_iter().next().expect("found");
    assert!(!body.contains("fn revision"));
    let fields = type_body(source, &name).expect("found");
    assert!(
        !INTERIOR_STATE.iter().any(|marker| fields.contains(*marker)),
        "a plain `f32` is not interior state"
    );
}
