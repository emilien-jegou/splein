// Responsibility: The documentation pages' `path:line` citations resolve, and the line is real.

// The pages argue from the source: "this is the arm that does it, `component.rs:77`". A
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
// Which citations are claims about *this* tree is decided from the filesystem, never from a
// list of crate names, so adding a crate does not silently widen the hole:
//
// | The page writes | It means |
// | :--- | :--- |
// | `crates/core/riode-core/src/dsl/component.rs:77` | this file, from the workspace root |
// | `riode-core/src/dsl/component.rs:77` | this file, spelled from its crate root |
// | `crates/app/src/view.rs:88` | a *sample*: the first two segments are not a crate here |
// | `view.rs:88` | **not checked** — a bare name cannot be told from one in the app the page teaches (`examples/demo1/view.rs` is a real file with that name) |

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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
    out.sort();
    out
}

/// Every `.rs` file under `crates/` and `examples/`.
fn sources(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.join("crates"), root.join("examples")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if entry.file_name() == "target" {
                    continue;
                }
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// A character a path token may contain.
fn is_path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-')
}

/// The line number a `:NN`, `:NN-MM`, `:NN–MM` or `:NN:CC` tail names — the *last* line it
/// claims, so a range is checked at its end.
fn leading_line(rest: &str) -> Option<usize> {
    let rest = rest.strip_prefix(':')?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let first: usize = digits.parse().ok()?;
    let after = &rest[digits.len()..];
    let mut tail = after.chars();
    match tail.next() {
        // A range: `102-107`, `102–107` (the pages use an en dash).
        Some('-') | Some('–') => {
            let mut high = tail.as_str();
            let digits: String = high.chars().take_while(char::is_ascii_digit).collect();
            high = &high[digits.len()..];
            digits.parse().ok().or(Some(first))
        }
        // A rust span: `:88:9` names line 88, column 9.
        Some(':') => Some(first),
        _ => Some(first),
    }
}

/// Every `file.rs:NN` citation in `text`, as the path as written and the last line claimed.
fn citations(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut token = String::new();
    for (i, c) in text.char_indices() {
        if is_path_char(c) {
            token.push(c);
            continue;
        }
        if c == ':' && token.ends_with(".rs") {
            if let Some(line) = leading_line(&text[i..]) {
                out.push((std::mem::take(&mut token), line));
            }
        }
        token.clear();
    }
    out
}

/// The files a citation could mean, or `None` when it is not a claim about this tree.
///
/// `Some(vec![])` means "this tree should have it, and does not" — the case a deleted or
/// renamed file produces, which must fail.
fn resolve(root: &Path, cited: &str, sources: &[PathBuf]) -> Option<Vec<PathBuf>> {
    if !cited.contains('/') {
        // A bare file name is not checkable: a page printing a sample backtrace writes
        // `view.rs:88`, and `examples/demo1/view.rs` is a real file of that name, so
        // matching by name would bind a sample to a source file and check the wrong
        // thing. The pages spell their citations from a root; a bare name is not one.
        return None;
    }
    let direct = root.join(cited);
    if direct.is_file() {
        return Some(vec![direct]);
    }
    let suffix = format!("/{cited}");
    let spelled_from_a_crate_root: Vec<PathBuf> = sources
        .iter()
        .filter(|path| path.to_string_lossy().ends_with(&suffix))
        .cloned()
        .collect();
    if !spelled_from_a_crate_root.is_empty() {
        return Some(spelled_from_a_crate_root);
    }
    // Neither spelling resolves. Is the *crate* here? Then the page meant a file this tree
    // used to have, which is stale rather than illustrative.
    let mut segments = cited.split('/');
    let (Some(area), Some(name)) = (segments.next(), segments.next()) else {
        return None;
    };
    let claimed = matches!(area, "crates" | "examples" | "documentation");
    let crate_is_here = root.join(area).join(name).is_dir();
    (claimed && crate_is_here).then_some(Vec::new())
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
    let mut checked = 0;

    for page in pages(&root) {
        let Ok(text) = std::fs::read_to_string(&page) else {
            continue;
        };
        let page_name = page
            .strip_prefix(&root)
            .unwrap_or(&page)
            .to_string_lossy()
            .into_owned();
        for (cited, line) in citations(&text) {
            let Some(candidates) = resolve(&root, &cited, &sources) else {
                continue;
            };
            checked += 1;
            if candidates.is_empty() {
                failures.insert(format!("{page_name}: cites {cited}, which does not exist"));
                continue;
            }
            // One candidate must be long enough: a split can keep the name and move the
            // line into a shorter sibling.
            if !candidates.iter().any(|path| line_count(path) >= line) {
                let longest = candidates.iter().map(|path| line_count(path)).max().unwrap_or(0);
                failures.insert(format!(
                    "{page_name}: cites {cited}:{line}, but the longest candidate has {longest} lines"
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "documentation cites lines that are not there:\n{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
    // A probe that silently checks nothing is worse than none: the pages do cite source, so
    // a run that resolves zero citations means the extractor stopped matching.
    assert!(
        checked >= 2,
        "the pages cite source, so a run that resolves fewer than the two citations the \
         argument pages carry means the extractor stopped matching; found {checked}"
    );
}

#[test]
fn a_citation_is_a_path_then_a_line() {
    let cases = [
        ("`component.rs:77`", vec![("component.rs", 77)]),
        ("`src/view.rs:88:9`", vec![("src/view.rs", 88)]),
        ("text_props.rs:102-107", vec![("text_props.rs", 107)]),
        ("text_props.rs:102–107", vec![("text_props.rs", 107)]),
        ("no citation here", vec![]),
        ("component.rs: not a line", vec![]),
    ];
    for (text, expected) in cases {
        let found: Vec<(String, usize)> = citations(text);
        let expected: Vec<(String, usize)> = expected
            .into_iter()
            .map(|(name, line)| (name.to_string(), line))
            .collect();
        assert_eq!(found, expected, "parsing {text:?}");
    }
}

#[test]
fn a_sample_path_is_not_a_claim_about_this_tree() {
    let root = workspace_root();
    let sources = sources(&root);
    // The panic backtrace a page prints comes from an app the reader writes.
    assert_eq!(resolve(&root, "crates/app/src/view.rs", &sources), None);
    // A bare name is not a claim: it could be the page's own sample.
    assert_eq!(resolve(&root, "view.rs", &sources), None);
    // A path spelled from a crate root is a claim, and resolves.
    assert!(resolve(&root, "riode-core/src/dsl/component.rs", &sources).is_some_and(|c| !c.is_empty()));
    // A crate that exists but a file that does not is stale, not illustrative.
    assert_eq!(
        resolve(&root, "crates/core/riode-core/src/gone.rs", &sources),
        Some(Vec::new())
    );
}
