// Responsibility: The backend-vocabulary rule — a module that is supposed to know nothing about a
// rasterizer must not name one, so the Zero-GPU contract is checked by the gate instead of by review.

use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::Config;

/// Words that exist only inside a rasterizer's model.
///
/// Deliberately short. `uniform`, `binding`, `device` and `dpr` all have honest meanings outside a
/// GPU — a uniform value, an input device, a device pixel ratio — so a rule that named them would
/// report prose and be muted within a week. These five (and `wgsl`) have no such second life, which
/// is what makes a hit a fact rather than a style opinion.
pub(crate) const BACKEND_WORDS: &[&str] = &[
    "wgpu",
    "swapchain",
    "bind_group",
    "pipeline_layout",
    "shader",
];

/// Reports every backend word in a code line under one of the configured neutral roots.
///
/// Comments are not code: a doc comment explaining that a blit meets the swapchain is a module
/// telling the reader *where* its pixels go, and the contract is about what the module can reach.
/// A string literal in code is still code — an error message naming `wgpu` is the module knowing
/// the name of a backend.
pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    if config.neutral_roots.is_empty() {
        return violations;
    }
    for path in files::rust_files(root, config) {
        let relative = files::relative(root, &path);
        if !config.is_neutral(&relative) {
            continue;
        }
        if let Some(found) = offending_line(&files::lines(&path)) {
            violations.insert(("backend-vocabulary".into(), format!("{relative}:{found}")));
        }
    }
    violations
}

/// The first line that names a backend, if one does.
///
/// One finding per file rather than per line: the gate's output stays readable, and a module that
/// has the vocabulary in it needs the same edit at every site.
fn offending_line(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .find(|(_, line)| names_a_backend(without_comment(line)))
        .map(|(index, _)| index + 1)
}

/// A line reduced to the part a compiler would see.
///
/// Only `//`-starting comments and trailing comments are removed: block comments are rare in this
/// tree and a doc comment is the case that matters, because that is where a neutral module's
/// author explains what a backend does with its output.
fn without_comment(line: &str) -> &str {
    let text = line.trim_start();
    if text.starts_with("//") {
        return "";
    }
    match line.find("//") {
        // A `//` inside a string literal is not a comment, but a string that contains one and a
        // backend word is a rare enough shape that erring towards silence is right here: the rule
        // reports facts, and a false positive costs the rule its credibility.
        Some(at) => &line[..at],
        None => line,
    }
}

/// Whether `code` contains one of [`BACKEND_WORDS`] as a whole word.
fn names_a_backend(code: &str) -> bool {
    let lower = code.to_ascii_lowercase();
    BACKEND_WORDS.iter().any(|word| {
        lower.match_indices(word).any(|(at, _)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + word.len()..].chars().next();
            !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
        })
    })
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
#[path = "neutrals_tests.rs"]
mod tests;
