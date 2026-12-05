// Responsibility: The best-practice rules — preferred spellings warned with the spelling that
// replaces them, never failing the gate on their own.

use std::path::Path;

use crate::baseline::Violations;
use crate::calls;
use crate::elements;
use crate::files;
use crate::practices_table::{Matcher, MAX_POSITIONAL};

/// Re-exported so the policy's printout and hints read the one table without
/// knowing it moved.
pub(crate) use crate::practices_table::PRACTICES;
use crate::Config;

/// Arguments whose meaning cannot be read at the call site.
const OPAQUE_ARGUMENTS: &[&str] = &[
    "true",
    "false",
    "None",
    "vec![]",
    "Vec::new()",
    "Default::default()",
    "\"\"",
    "&[]",
];

/// Collects one finding per site of every rule in [`PRACTICES`].
///
/// Textual by design, like every other rule here: the linter runs in its own
/// process and must not need the workspace to type-check. A false negative costs
/// a review comment; a false positive costs a muted rule, so the matchers are
/// narrow — a needle, an opening parenthesis and a quote; an attribute name, an
/// `=` and a quote; a call's own argument list, counted at depth zero.
pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    for path in files::rust_files(root, config) {
        let relative = files::relative(root, &path);
        // Tests, benches and examples are the developer's own code: a fixture
        // legitimately builds the run-time form to pin its behaviour.
        if files::is_test_path(&relative) {
            continue;
        }
        let lines = files::lines(&path);
        let test_regions = files::cfg_test_regions(&lines);
        let in_test = |number: usize| {
            test_regions
                .iter()
                .any(|(start, end)| number >= *start && number <= *end)
        };
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            if in_test(number) || line.trim_start().starts_with("//") {
                continue;
            }
            for practice in PRACTICES {
                let found = match &practice.matcher {
                    Matcher::Literal(needles) => needles
                        .iter()
                        .any(|needle| parses_a_literal(line, needle)),
                    Matcher::OpaqueArguments
                    | Matcher::HookArity
                    | Matcher::Call(_)
                    | Matcher::TextChild
                    | Matcher::RedundantBraces
                    | Matcher::PropSeparator => false,
                };
                if found {
                    record(&mut violations, practice.id, &relative, number);
                }
            }
        }
        for line in calls::wide_signatures(&lines, MAX_POSITIONAL) {
            if !in_test(line) {
                record(&mut violations, "shorthand-arity", &relative, line);
            }
        }
        for (start, text) in elements::view_blocks(&lines) {
            for practice in PRACTICES {
                for offset in element_sites(&practice.matcher, &text) {
                    // The block keeps its newlines, so an offset still names the
                    // line a human has to edit.
                    let line = start + text[..offset].matches('\n').count();
                    if !in_test(line) {
                        record(&mut violations, practice.id, &relative, line);
                    }
                }
            }
        }
        for (start, text) in calls::statements(&lines) {
            if in_test(start) {
                continue;
            }
            for (callee, arguments) in calls::call_sites(&text) {
                let arguments = calls::arguments(&arguments);
                for practice in PRACTICES {
                    let found = match &practice.matcher {
                        Matcher::OpaqueArguments => {
                            arguments
                                .iter()
                                .filter(|argument| is_opaque(argument.as_str()))
                                .count()
                                >= 2
                        }
                        Matcher::HookArity => {
                            is_hook(&callee) && arguments.len() > MAX_POSITIONAL
                        }
                        Matcher::Call(names) => names.contains(&last_segment(&callee)),
                        Matcher::Literal(_)
                        | Matcher::TextChild
                        | Matcher::RedundantBraces
                        | Matcher::PropSeparator => false,
                    };
                    if found {
                        record(&mut violations, practice.id, &relative, start);
                    }
                }
            }
        }
    }
    violations
}

/// The sites one element-level matcher finds in a `view!` block.
fn element_sites(matcher: &Matcher, text: &str) -> Vec<usize> {
    match matcher {
        Matcher::TextChild => elements::text_child_sites(text),
        Matcher::RedundantBraces => elements::redundant_brace_sites(text),
        Matcher::PropSeparator => elements::underscore_event_sites(text),
        _ => Vec::new(),
    }
}

fn record(violations: &mut Violations, id: &str, relative: &str, line: usize) {
    violations.insert((format!("practice:{id}"), format!("{relative}:{line}")));
}

/// Whether `line` parses one of `needle`'s grammars from a string literal.
fn parses_a_literal(line: &str, needle: &str) -> bool {
    line.match_indices(needle).any(|(at, _)| {
        let Some(rest) = line[at + needle.len()..].strip_prefix('(') else {
            return false;
        };
        is_literal(rest.trim_start())
    })
}

/// Whether `text` opens with a string literal, raw (`r"…"`, `r#"…"#`) or not.
fn is_literal(text: &str) -> bool {
    text.starts_with('"') || text.starts_with("r\"") || text.starts_with("r#")
}

/// Whether an argument's meaning is unreadable at the call site.
fn is_opaque(argument: &str) -> bool {
    OPAQUE_ARGUMENTS.contains(&argument.trim())
}

/// Whether `callee`'s last path segment is a hook.
fn is_hook(callee: &str) -> bool {
    last_segment(callee).starts_with("use_")
}

/// The last segment of a path callee: `riode::use_layout` reports `use_layout`.
fn last_segment(callee: &str) -> &str {
    callee.rsplit("::").next().unwrap_or(callee)
}

#[cfg(test)]
#[path = "fixture.rs"]
mod fixture;

#[cfg(test)]
#[path = "practices_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "practices_spelling_tests.rs"]
mod spelling_tests;
