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

use crate::practices_matchers::{
    binds_identity_to_display, double_signal_call, is_hook, is_opaque, last_segment,
    parses_a_literal,
};
/// Re-exported so the policy's printout and hints read the one table without
/// knowing it moved.
pub(crate) use crate::practices_table::PRACTICES;
use crate::Config;

/// Collects one finding per site of every rule in [`PRACTICES`].
///
/// Textual by design, like every other rule here: the linter runs in its own
/// process and must not need the workspace to type-check. A false negative costs
/// a review comment; a false positive costs a muted rule, so the matchers are
/// narrow — a needle, an opening parenthesis and a quote; an attribute name, an
/// `=` and a quote; a call's own argument list, counted at depth zero.
pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    let sources: Vec<_> = files::rust_files(root, config)
        .into_iter()
        .map(|path| {
            let relative = files::relative(root, &path);
            (relative, files::lines(&path))
        })
        .filter(|(relative, _)| !files::is_test_path(relative))
        .collect();
    let mut signal_fields = std::collections::HashSet::new();
    let mut signal_methods = std::collections::HashSet::new();
    for (_, lines) in &sources {
        let test_regions = files::cfg_test_regions(lines);
        let shipped: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                !test_regions
                    .iter()
                    .any(|(start, end)| *index + 1 >= *start && *index + 1 <= *end)
            })
            .map(|(_, line)| line.clone())
            .collect();
        signal_fields.extend(crate::practices_matchers::signal_fields(&shipped));
        signal_methods.extend(crate::practices_matchers::signal_methods(&shipped));
    }
    for (relative, lines) in sources {
        violations
            .extend(FileScan::new(&relative, lines, &signal_fields, &signal_methods).inspect());
    }
    violations
}

struct FileScan<'a> {
    relative: &'a str,
    signal_fields: &'a std::collections::HashSet<String>,
    signal_methods: &'a std::collections::HashSet<String>,
    lines: Vec<String>,
    allowed: Allowed,
    test_regions: Vec<(usize, usize)>,
    violations: Violations,
}

impl<'a> FileScan<'a> {
    fn new(
        relative: &'a str,
        lines: Vec<String>,
        signal_fields: &'a std::collections::HashSet<String>,
        signal_methods: &'a std::collections::HashSet<String>,
    ) -> Self {
        let allowed = Allowed::read(&lines);
        let test_regions = files::cfg_test_regions(&lines);
        Self {
            relative,
            signal_fields,
            signal_methods,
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
                    Matcher::DoubleSignalCall => {
                        double_signal_call(line, self.signal_fields, self.signal_methods)
                    }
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
                | Matcher::LongBody
                | Matcher::DoubleSignalCall => false,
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

#[cfg(test)]
#[path = "fixture.rs"]
mod fixture;

#[cfg(test)]
#[path = "practices_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "practices_double_call_tests.rs"]
mod double_call_tests;

#[cfg(test)]
#[path = "practices_spelling_tests.rs"]
mod spelling_tests;
