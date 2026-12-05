// Responsibility: The panic-site rule — a `panic!` in shipped code must be on the
// allow-list, and the allow-list is the repository's panic policy in one place.

use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::Config;

/// The macros that abort the frame or the process, without their `!` — the bang
/// is matched separately so this rule's own table is not a site it reports.
///
/// `assert!` and `unwrap` are deliberately out: they are invariants with their
/// own review, and flagging every one would bury the signal. `todo` and
/// `unimplemented` are in because a placeholder that ships is the same failure
/// with a friendlier name.
const PANIC_MACROS: [&str; 4] = ["panic", "unreachable", "todo", "unimplemented"];

/// Collects one violation per panic site in code that must not panic.
///
/// The scope is the configuration's: every file under `roots` minus
/// `panic_skip`, minus test sources. There is no directory name baked in here,
/// because a consuming project's layout is not this repository's.
///
/// Each entry is `(panic-site, <file>:<line>)`, so the baseline names the exact
/// line: a new panic anywhere fails, and moving code does not silently inherit
/// an old exemption.
pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    for path in files::rust_files(root, config) {
        let relative = files::relative(root, &path);
        if is_skipped(&relative, config) || is_test_path(&relative) {
            continue;
        }
        if config
            .panic_allow
            .iter()
            .any(|allowed| relative.starts_with(allowed.as_str()))
        {
            continue;
        }
        for line in offending_lines(&path) {
            violations.insert(("panic-site".into(), format!("{relative}:{line}")));
        }
    }
    violations
}

/// Whether `relative` sits under a `panic_skip` prefix.
///
/// Compared on path components, so `panic_skip: ["examples"]` skips
/// `examples/demo/src/lib.rs` and does not skip `crates/api/src/examples.rs`.
fn is_skipped(relative: &str, config: &Config) -> bool {
    config.panic_skip.iter().any(|prefix| {
        let prefix = prefix.trim_end_matches('/');
        relative == prefix
            || relative
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// Test, bench and example sources: a panic there is a failed test, which is
/// how a test reports.
fn is_test_path(relative: &str) -> bool {
    relative.contains("/tests/")
        || relative.contains("/benches/")
        || relative.contains("/examples/")
        || relative.ends_with("_tests.rs")
        || relative.ends_with("_probe.rs")
        || relative.ends_with("/tests.rs")
}

/// Line numbers (1-based) of panic macros outside comments and `#[cfg(test)]` modules.
fn offending_lines(path: &Path) -> Vec<usize> {
    let lines = files::lines(path);
    let test_regions = cfg_test_regions(&lines);
    let mut out = Vec::new();
    let mut in_block_comment = false;
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        if test_regions
            .iter()
            .any(|(start, end)| number >= *start && number <= *end)
        {
            continue;
        }
        let trimmed = line.trim_start();
        if in_block_comment {
            in_block_comment = !trimmed.contains("*/");
            continue;
        }
        if trimmed.starts_with("/*") {
            in_block_comment = !trimmed.contains("*/");
            continue;
        }
        // A comment that *mentions* `panic!` is documentation, not a site.
        if trimmed.starts_with("//") {
            continue;
        }
        if has_site(line) {
            out.push(number);
        }
    }
    out
}

/// Whether the line calls one of the table's macros, `!` included.
fn has_site(line: &str) -> bool {
    PANIC_MACROS.iter().any(|name| {
        line.match_indices(name)
            .any(|(index, _)| line[index + name.len()..].starts_with('!'))
    })
}

/// The line range of every `#[cfg(test)] mod … { }`, brace-matched.
fn cfg_test_regions(lines: &[String]) -> Vec<(usize, usize)> {
    let mut regions = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !lines[index].trim_start().starts_with("#[cfg(test)]") {
            index += 1;
            continue;
        }
        let start = index + 1;
        // The module may open on the attribute's own line or the next one.
        let mut depth = 0;
        let mut cursor = index;
        let mut opened = false;
        while cursor < lines.len() {
            depth += lines[cursor].matches('{').count() as i32;
            depth -= lines[cursor].matches('}').count() as i32;
            if depth > 0 {
                opened = true;
            }
            if opened && depth <= 0 {
                regions.push((start, cursor + 1));
                index = cursor;
                break;
            }
            cursor += 1;
        }
        if !opened {
            // A `#[cfg(test)]` that guides an item rather than opening a module.
            index += 1;
        } else if cursor >= lines.len() {
            regions.push((start, lines.len()));
            break;
        }
        index += 1;
    }
    regions
}

#[cfg(test)]
#[path = "panics_tests.rs"]
mod tests;
