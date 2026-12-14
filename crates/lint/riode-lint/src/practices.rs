// Responsibility: The best-practice rules — preferred spellings warned with the spelling that
// replaces them, never failing the gate on their own.

use std::path::Path;

use crate::allow::Allowed;
use crate::baseline::Violations;
use crate::bodies;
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
        if !files::is_test_path(&relative) {
            violations.extend(FileScan::new(&relative, files::lines(&path)).inspect());
        }
    }
    violations
}

struct FileScan<'a> {
    relative: &'a str,
    lines: Vec<String>,
    allowed: Allowed,
    test_regions: Vec<(usize, usize)>,
    violations: Violations,
}

impl<'a> FileScan<'a> {
    fn new(relative: &'a str, lines: Vec<String>) -> Self {
        let allowed = Allowed::read(&lines);
        let test_regions = files::cfg_test_regions(&lines);
        Self {
            relative,
            lines,
            allowed,
            test_regions,
            violations: Violations::new(),
        }
    }

    fn inspect(mut self) -> Violations {
        self.inspect_lines();
        self.inspect_signatures();
        self.inspect_elements();
        self.inspect_bodies();
        self.inspect_calls();
        self.violations
    }

    fn in_test(&self, number: usize) -> bool {
        self.test_regions
            .iter()
            .any(|(start, end)| number >= *start && number <= *end)
    }

    fn inspect_lines(&mut self) {
        for (index, line) in self.lines.iter().enumerate() {
            let number = index + 1;
            if self.in_test(number) || line.trim_start().starts_with("//") {
                continue;
            }
            for practice in PRACTICES {
                let found = match &practice.matcher {
                    Matcher::Literal(needles) => {
                        needles.iter().any(|needle| parses_a_literal(line, needle))
                    }
                    Matcher::DisplayIdentity => binds_identity_to_display(line),
                    Matcher::OpaqueArguments
                    | Matcher::HookArity
                    | Matcher::Call(_)
                    | Matcher::TextChild
                    | Matcher::RedundantBraces
                    | Matcher::PropSeparator
                    | Matcher::LongBody => false,
                };
                if found {
                    record(
                        &mut self.violations,
                        &self.allowed,
                        self.relative,
                        practice.id,
                        number,
                    );
                }
            }
        }
    }

    fn inspect_signatures(&mut self) {
        for line in calls::wide_signatures(&self.lines, MAX_POSITIONAL) {
            if !self.in_test(line) {
                record(
                    &mut self.violations,
                    &self.allowed,
                    self.relative,
                    "shorthand-arity",
                    line,
                );
            }
        }
    }

    fn inspect_elements(&mut self) {
        for (start, text) in elements::view_blocks(&self.lines) {
            for practice in PRACTICES {
                for offset in element_sites(&practice.matcher, &text) {
                    // The block keeps its newlines, so an offset still names the
                    // line a human has to edit.
                    let line = start + text[..offset].matches('\n').count();
                    if !self.in_test(line) {
                        record(
                            &mut self.violations,
                            &self.allowed,
                            self.relative,
                            practice.id,
                            line,
                        );
                    }
                }
            }
        }
    }

    fn inspect_bodies(&mut self) {
        for line in bodies::long_bodies(&self.lines, bodies::BODY_BUDGET) {
            if !self.in_test(line) {
                record(
                    &mut self.violations,
                    &self.allowed,
                    self.relative,
                    "long-body",
                    line,
                );
            }
        }
    }

    fn inspect_calls(&mut self) {
        for (start, text) in calls::statements(&self.lines) {
            if self.in_test(start) {
                continue;
            }
            for (callee, arguments) in calls::call_sites(&text) {
                self.inspect_call(&callee, &calls::arguments(&arguments), start);
            }
        }
    }

    fn inspect_call(&mut self, callee: &str, arguments: &[String], line: usize) {
        for practice in PRACTICES {
            let found = match &practice.matcher {
                Matcher::OpaqueArguments => {
                    arguments
                        .iter()
                        .filter(|argument| is_opaque(argument.as_str()))
                        .count()
                        >= 2
                }
                Matcher::HookArity => is_hook(callee) && arguments.len() > MAX_POSITIONAL,
                Matcher::Call(names) => names.contains(&last_segment(callee)),
                Matcher::Literal(_)
                | Matcher::TextChild
                | Matcher::RedundantBraces
                | Matcher::PropSeparator
                | Matcher::DisplayIdentity
                | Matcher::LongBody => false,
            };
            if found {
                record(
                    &mut self.violations,
                    &self.allowed,
                    self.relative,
                    practice.id,
                    line,
                );
            }
        }
    }
}

/// Records one finding unless the source line explicitly allows the rule.
fn record(violations: &mut Violations, allowed: &Allowed, relative: &str, id: &str, line: usize) {
    let check = format!("practice:{id}");
    if !allowed.permits(line, &check) {
        violations.insert((check, format!("{relative}:{line}")));
    }
}

/// The sites one element-level matcher finds in a `view!` block.
fn element_sites(matcher: &Matcher, text: &str) -> Vec<usize> {
    match matcher {
        Matcher::TextChild => elements::text_child_sites(text),
        Matcher::RedundantBraces => elements::redundant_brace_sites(text),
        Matcher::PropSeparator => elements::snake_attribute_sites(text),
        _ => Vec::new(),
    }
}

/// Whether `line` bounds a type parameter by `Display` or `ToString`.
///
/// The needle is the bound sign in front of the word, not the word: `fmt::Display`
/// and `riode::Display` are paths, and a plain substring rule would report every
/// one of them as an identity by rendering.
fn binds_identity_to_display(line: &str) -> bool {
    ["Display", "ToString"].iter().any(|word| {
        line.match_indices(word).any(|(at, _)| {
            let after = &line[at + word.len()..];
            if after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                return false; // `DisplayList` is another word
            }
            let before = line[..at].trim_end();
            match before.chars().next_back() {
                Some('+') => true,
                Some(':') => !before[..before.len() - 1].trim_end().ends_with(':'),
                _ => false,
            }
        })
    })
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
