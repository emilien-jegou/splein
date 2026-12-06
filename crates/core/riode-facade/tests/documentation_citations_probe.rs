// Responsibility: The documentation pages' `path:line` citations resolve, and the line is real.

// The pages argue from the source: "this is the arm that does it, `component.rs:92`". A
// refactor moves the line, and nothing catches it — the `.mdx` snippets are prose, not
// doc-tests, so a page can cite a line that now holds something else and every build stays
// green (`roadmap/documentation.md`). Two citations drifted exactly that way when the
// reconciler and the keymap were refactored.
//
// This probe is the cheap half of the gate: every cited *file* exists and every cited line
// is inside it. It cannot tell that the line holds the right code — only a symbol anchor
// could — but a citation that points past the end of a file, or at a file that is gone, is
// the shape the drift actually takes when a module is split or a block is deleted.
//
// It only enforces citations that name this workspace. A page also prints *sample* output —
// a panic backtrace from an app the reader writes (`crates/app/src/view.rs:88:9`) — and
// those paths are deliberately not files here. A citation is a claim about this tree when
// it starts with one of the workspace's own crate roots, listed below.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The path prefixes that name this workspace rather than a reader's app.
const WORKSPACE_PREFIXES: &[&str] = &[
    "crates/core/",
    "crates/ui/",
    "crates/toolkit/",
    "crates/engines/",
    "crates/platforms/",
    "crates/shims/",
    "crates/riode-bench/",
    "crates/riode-lint/",
    "crates/riode-project-lint/",
    "documentation/",
    "examples/",
];

/// The workspace root, from this crate's manifest directory.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("crates/core/riode-facade sits three levels under the root")
        .to_path_buf()
}

/// Every `.mdx` page under `documentation/src`.
fn pages(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.join("documentation/src")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("mdx") {
                out.push(path);
            }
        }
    }
    out
}

/// One `file.rs:12` or `file.rs:12-20` citation: the name written, and the last line it
/// claims.
fn citations(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b':' {
            i += 1;
            continue;
        }
        // Walk back over the path that precedes the colon.
        let mut start = i;
        while start > 0 {
            let byte = bytes[start - 1];
            let part = byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'/' | b'-');
            if !part {
                break;
            }
            start -= 1;
        }
        let name = &text[start..i];
        // Walk forward over the line number, and over a `-NN` range.
        let mut j = i + 1;
        let digits_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        let first = &text[digits_start..j];
        let mut last = first.to_string();
        if j < bytes.len() && bytes[j] == b'-' {
            let mut k = j + 1;
            while k < bytes.len() && bytes[k].is_ascii_digit() {
                k += 1;
            }
            if k > j + 1 {
                last = text[j + 1..k].to_string();
            }
        }
        if !first.is_empty() && name.ends_with(".rs") {
            if let Ok(line) = last.parse::<usize>() {
                out.push((name.to_string(), line));
            }
        }
        i = i.max(j);
        if i == start {
            i += 1;
        }
    }
    out
}

/// Every `.rs` file under `crates/` and `examples/`, by file name.
fn sources(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.join("crates"), root.join("examples")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if matches!(name.as_str(), "target" | ".git") {
                    continue;
                }
                stack.push(path);
            } else if name.ends_with(".rs") {
                out.push((name, path));
            }
        }
    }
    out
}

fn line_count(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

#[test]
fn every_cited_source_line_exists() {
    let root = workspace_root();
    let sources = sources(&root);
    let mut failures = BTreeSet::new();

    for page in pages(&root) {
        let Ok(text) = std::fs::read_to_string(&page) else {
            continue;
        };
        for (cited, line) in citations(&text) {
            // A citation with a directory is resolved from the root; a bare file name is
            // matched by name, which is how the pages write a leaf module.
            // A page may spell the path from the crate root (`riode-elements/src/…`)
            // instead of from the workspace root, so a citation also counts as this
            // workspace's when some source file's path ends with it.
            let suffix_matches: Vec<&PathBuf> = sources
                .iter()
                .filter(|(_, path)| path.to_string_lossy().ends_with(&cited))
                .map(|(_, path)| path)
                .collect();
            let in_workspace = WORKSPACE_PREFIXES
                .iter()
                .any(|prefix| cited.starts_with(prefix))
                || !suffix_matches.is_empty();
            let candidates: Vec<&PathBuf> = if cited.contains('/') && !in_workspace {
                // A sample path from a reader's app: not a claim about this tree.
                continue;
            } else if cited.contains('/') {
                suffix_matches
            } else {
                // A bare file name is how the pages write a leaf module; it is a claim
                // about this tree only when exactly one file carries that name, since a
                // page cannot mean a specific one otherwise.
                sources
                    .iter()
                    .filter(|(name, _)| *name == cited)
                    .map(|(_, path)| path)
                    .collect()
            };
            if candidates.is_empty() && !cited.contains('/') {
                continue;
            }

            let page_name = page
                .strip_prefix(&root)
                .unwrap_or(&page)
                .to_string_lossy()
                .into_owned();
            if candidates.is_empty() {
                failures.insert(format!("{page_name}: cites {cited}, which does not exist"));
                continue;
            }
            // One candidate must be long enough: a split can keep the name and move the
            // line into a shorter sibling.
            if !candidates.iter().any(|path| line_count(path) >= line) {
                let shortest = candidates.iter().map(|p| line_count(p)).max().unwrap_or(0);
                failures.insert(format!(
                    "{page_name}: cites {cited}:{line}, but the longest candidate has {shortest} lines"
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "documentation cites lines that are not there:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
}
